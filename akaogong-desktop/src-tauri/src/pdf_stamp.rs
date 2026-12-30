//! 给导出的 PDF 叠加页脚页码（8.5pt 视觉大小，居中，纯矢量绘制）。
//!
//! Windows 的 WebView2 PrintToPdf 与 macOS 的 WKWebView PDF 输出结构不同：
//! - WebView2 生成经典 PDF 1.4（xref 表、页面字典明文）；
//! - macOS 打印出的 PDF 往往把 /Resources 做成间接引用，且字体子集无法复用。
//!
//! 因此这里不改动任何字体资源，直接用矩形拼出 `- n -` 的七段数字，并把新的内容流
//! 挂到页面 `/Contents` 最前面（使用页面默认坐标，不受原内容图形状态影响），
//! 最后以增量更新（incremental update）追加 xref / trailer，`/Prev` 指回原 xref。
//!
//! 任何一步不符合预期都返回 Err，调用方忽略即可（PDF 已正常导出，仅少页码）。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn find_bytes(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from >= haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

fn find_bytes_last(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .rposition(|w| w == needle)
}

fn parse_f64_token(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok()
}

/// 从 `<<` 开始扫描到配对的 `>>`，返回结束位置（紧跟在 `>>` 之后）。
fn dict_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if start + 2 > bytes.len() || &bytes[start..start + 2] != b"<<" {
        return None;
    }
    let mut i = start;
    let mut depth = 0i32;
    while i + 1 < bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'<' {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'>' && bytes[i + 1] == b'>' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// 读取经典 xref 表：对象号 -> 文件字节偏移。
fn parse_xref_table(data: &[u8], xref_offset: usize) -> Result<BTreeMap<u32, u32>, String> {
    let end = find_bytes(data, b"trailer", xref_offset).unwrap_or(data.len().min(xref_offset + 2_000_000));
    let table = std::str::from_utf8(&data[xref_offset..end]).map_err(|_| "xref 表不是有效文本".to_string())?;
    let lines: Vec<&str> = table.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    let mut offsets = BTreeMap::new();
    if lines.get(0).map(|l| *l != "xref").unwrap_or(true) {
        return Err("不是经典 xref 表".to_string());
    }
    let mut idx = 1usize;
    while idx < lines.len() {
        let header = lines[idx];
        if header.starts_with("trailer") {
            break;
        }
        let parts: Vec<&str> = header.split_whitespace().collect();
        if parts.len() != 2 {
            return Err("xref 子段头解析失败".to_string());
        }
        let start = parts[0].parse::<u32>().map_err(|_| "xref 起始对象号无效".to_string())?;
        let count = parts[1].parse::<u32>().map_err(|_| "xref 对象数量无效".to_string())?;
        idx += 1;
        for i in 0..count {
            let entry = *lines.get(idx).ok_or_else(|| "xref 条目缺失".to_string())?;
            idx += 1;
            let fields: Vec<&str> = entry.split_whitespace().collect();
            if fields.len() < 3 {
                continue;
            }
            if fields[2] == "n" {
                if let Ok(off) = fields[0].parse::<u32>() {
                    offsets.insert(start + i, off);
                }
            }
        }
    }
    Ok(offsets)
}

/// 读取一个普通字典对象（页面/页面树节点/目录对象），返回 `<<...>>` 文本。
fn read_dict_object(data: &[u8], offsets: &BTreeMap<u32, u32>, obj_num: u32) -> Result<String, String> {
    let offset = *offsets.get(&obj_num).ok_or_else(|| format!("对象 {obj_num} 不在 xref 中"))? as usize;
    let tail = &data[offset.min(data.len())..];
    let head = format!("{obj_num} 0 obj");
    let head_pos = find_bytes(tail, head.as_bytes(), 0).ok_or_else(|| format!("对象 {obj_num} 头部不匹配"))?;
    let after_head = head_pos + head.len();
    let obj_start = find_bytes(tail, b"<<", after_head).ok_or_else(|| format!("对象 {obj_num} 缺少字典"))?;
    let text_end = find_bytes(tail, b"endobj", obj_start).unwrap_or(tail.len());
    let dict_text = std::str::from_utf8(&tail[obj_start..text_end]).map_err(|_| format!("对象 {obj_num} 不是有效文本"))?;
    let dict_text = dict_text.trim();
    let end = dict_end(dict_text, 0).ok_or_else(|| format!("对象 {obj_num} 字典不完整"))?;
    Ok(dict_text[..end].to_string())
}

fn extract_ref_after(dict: &str, key: &str) -> Option<u32> {
    let pos = dict.find(key)?;
    let rest = dict[pos + key.len()..].trim_start();
    let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if num.is_empty() {
        return None;
    }
    let after = rest[num.len()..].trim_start();
    let mut parts = after.split_whitespace();
    let gen = parts.next()?;
    let kind = parts.next()?;
    if gen.chars().all(|c| c.is_ascii_digit()) && kind == "R" {
        num.parse::<u32>().ok()
    } else {
        None
    }
}

/// 按 /Pages 树的 /Kids 顺序收集所有页面对象号。
fn collect_pages(
    data: &[u8],
    offsets: &BTreeMap<u32, u32>,
    node_num: u32,
    depth: usize,
    out: &mut Vec<u32>,
) -> Result<(), String> {
    if depth > 32 {
        return Err("页面树层级过深".to_string());
    }
    let dict = match read_dict_object(data, offsets, node_num) {
        Ok(d) => d,
        Err(_) => return Ok(()),
    };
    let is_pages = dict.contains("/Type /Pages") || dict.contains("/Type/Pages");
    if is_pages && dict.contains("/Kids") {
        let kids_pos = dict.find("/Kids").ok_or_else(|| "页面树缺少 Kids".to_string())?;
        let open = dict[kids_pos..].find('[').map(|p| p + kids_pos).ok_or_else(|| "Kids 不是数组".to_string())?;
        let close = dict[open..].find(']').map(|p| p + open).ok_or_else(|| "Kids 数组未闭合".to_string())?;
        let inner = &dict[open + 1..close];
        let tokens: Vec<&str> = inner.split_whitespace().collect();
        let mut i = 0usize;
        while i + 2 < tokens.len() {
            if tokens[i + 2] == "R" {
                if let Ok(child) = tokens[i].parse::<u32>() {
                    collect_pages(data, offsets, child, depth + 1, out)?;
                }
                i += 3;
            } else {
                i += 1;
            }
        }
        return Ok(());
    }
    if dict.contains("/Contents") {
        out.push(node_num);
    }
    Ok(())
}

/// 字节级字典配对（流对象里可能含二进制，不能按 UTF-8 扫描）。
fn dict_end_bytes(bytes: &[u8], start: usize) -> Option<usize> {
    if start + 2 > bytes.len() || &bytes[start..start + 2] != b"<<" {
        return None;
    }
    let mut i = start;
    let mut depth = 0i32;
    while i + 1 < bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'<' {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'>' && bytes[i + 1] == b'>' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// 确认某个对象号对应的是内容流（而不是数组或其它对象），避免把引用数组误插进 `/Contents`。
fn is_stream_object(data: &[u8], offsets: &BTreeMap<u32, u32>, obj_num: u32) -> bool {
    let Some(offset) = offsets.get(&obj_num).copied() else {
        return false;
    };
    let tail = &data[(offset as usize).min(data.len())..];
    let head = format!("{obj_num} 0 obj");
    let Some(head_pos) = find_bytes(tail, head.as_bytes(), 0) else {
        return false;
    };
    let after_head = head_pos + head.len();
    let Some(obj_start) = find_bytes(tail, b"<<", after_head) else {
        return false;
    };
    let Some(end) = dict_end_bytes(tail, obj_start) else {
        return false;
    };
    // 用字节比较：流内容可能是二进制（FlateDecode），不能先转成 UTF-8
    let rest = &tail[end..];
    let rest = &rest[rest.iter().take_while(|b| b.is_ascii_whitespace()).count()..];
    rest.starts_with(b"stream")
}

fn parse_media_box(page_dict: &str) -> Option<(f64, f64, f64, f64)> {
    let pos = page_dict.find("/MediaBox")?;
    let open = page_dict[pos..].find('[').map(|p| p + pos)?;
    let close = page_dict[open..].find(']').map(|p| p + open)?;
    let nums: Vec<f64> = page_dict[open + 1..close]
        .split_whitespace()
        .filter_map(parse_f64_token)
        .collect();
    if nums.len() < 4 {
        return None;
    }
    let x0 = nums[0].min(nums[2]);
    let y0 = nums[1].min(nums[3]);
    let x1 = nums[0].max(nums[2]);
    let y1 = nums[1].max(nums[3]);
    Some((x0, y0, x1, y1))
}

/// 校验 `/Contents` 数组里的每个条目都是有效的内容流引用。
fn array_entries_are_streams(
    inner: &str,
    data: &[u8],
    offsets: &BTreeMap<u32, u32>,
) -> bool {
    let tokens: Vec<&str> = inner.split_whitespace().collect();
    let mut i = 0usize;
    while i < tokens.len() {
        if i + 2 >= tokens.len() || tokens[i + 2] != "R" {
            return false;
        }
        let Ok(obj_num) = tokens[i].parse::<u32>() else {
            return false;
        };
        if !tokens[i + 1].chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        if !is_stream_object(data, offsets, obj_num) {
            return false;
        }
        i += 3;
    }
    i > 0
}

/// 把新内容流挂到页面 `/Contents` 最前面（兼容单引用与数组两种写法）。
/// 若原 `/Contents` 不是内容流 / 内容流数组（结构超出预期），返回 Err 放弃加页码，保证原 PDF 不被破坏。
fn patch_page_contents(
    page_dict: &str,
    stream_id: u32,
    data: &[u8],
    offsets: &BTreeMap<u32, u32>,
) -> Result<String, String> {
    let mut out = page_dict.to_string();
    let contents_pos = out.find("/Contents").ok_or_else(|| "页面缺少 Contents".to_string())?;
    let after_key = contents_pos + "/Contents".len();
    let ws = out[after_key..].len() - out[after_key..].trim_start().len();
    let value_start = after_key + ws;
    if out[value_start..].starts_with('[') {
        let open = value_start;
        let close = out[open..].find(']').map(|p| p + open).ok_or_else(|| "Contents 数组未闭合".to_string())?;
        if !array_entries_are_streams(&out[open + 1..close], data, offsets) {
            return Err("Contents 数组不是内容流列表，跳过页码".to_string());
        }
        out.insert_str(open + 1, &format!("{} 0 R ", stream_id));
    } else {
        let rest = &out[value_start..];
        let bytes = rest.as_bytes();
        let mut end = 0usize;
        let mut tokens = 0usize;
        while end < bytes.len() {
            while end < bytes.len() && bytes[end].is_ascii_whitespace() {
                end += 1;
            }
            let token_start = end;
            while end < bytes.len() && !bytes[end].is_ascii_whitespace() && bytes[end] != b'>' {
                end += 1;
            }
            if end == token_start {
                break;
            }
            tokens += 1;
            if tokens == 3 {
                break;
            }
        }
        let original = rest[..end].trim().to_string();
        let ref_num = extract_ref_after(&format!("/Contents {}", original), "/Contents")
            .ok_or_else(|| "Contents 值无效".to_string())?;
        if !is_stream_object(data, offsets, ref_num) {
            return Err("Contents 引用不是内容流，跳过页码".to_string());
        }
        out.replace_range(
            value_start..value_start + end,
            &format!("[{} 0 R {}]", stream_id, original),
        );
    }
    Ok(out)
}

/// 7 段数码管笔画：a 上横、b 右上竖、c 右下竖、d 下横、e 左下竖、f 左上竖、g 中横。
fn digit_segments(ch: char) -> u8 {
    // bit: 0=a,1=b,2=c,3=d,4=e,5=f,6=g
    match ch {
        '0' => 0b0011_1111, // a b c d e f
        '1' => 0b0000_0110, // b c
        '2' => 0b0101_1011, // a b g e d
        '3' => 0b0100_1111, // a b g c d
        '4' => 0b0110_0110, // f g b c
        '5' => 0b0110_1101, // a f g c d
        '6' => 0b0111_1101, // a f g e c d
        '7' => 0b0000_0111, // a b c
        '8' => 0b0111_1111, // all
        '9' => 0b0110_1111, // a b c d f g
        _ => 0,
    }
}

fn push_seg(ops: &mut String, x: f64, y: f64, w: f64, h: f64) {
    ops.push_str(&format!("{:.2} {:.2} {:.2} {:.2} re f\n", x, y, w, h));
}

/// 用纯矢量矩形画 `- n -`，不依赖任何 PDF 字体资源。
/// 坐标直接用页面点（1/72 英寸），新内容流排在 Contents 最前面，此时 CTM 为默认单位矩阵。
fn page_number_stream(label_index: usize, x0: f64, y0: f64, page_w: f64) -> String {
    let label = format!("- {} -", label_index + 1);
    let digit_w = 4.25f64;
    let digit_h = 6.3f64;
    let stroke = 0.72f64;
    let gap = 1.35f64;
    let dash_w = 2.5f64;
    let space_w = 1.9f64;

    let advance = |ch: char| -> f64 {
        match ch {
            '-' => dash_w,
            ' ' => space_w,
            '0'..='9' => digit_w,
            _ => 0.0,
        }
    };
    let chars: Vec<char> = label.chars().collect();
    let text_w: f64 = chars.iter().map(|c| advance(*c)).sum::<f64>()
        + gap * (chars.len().saturating_sub(1)) as f64;
    let mut cursor = x0 + (page_w - text_w) / 2.0;
    let bottom = y0 + 22.0;
    let mid_y = bottom + (digit_h - stroke) / 2.0;

    let mut ops = String::from("q\n0.36 g\n");
    for ch in chars {
        match ch {
            '-' => {
                push_seg(&mut ops, cursor, mid_y, dash_w, stroke);
                cursor += dash_w + gap;
            }
            ' ' => {
                cursor += space_w + gap;
            }
            '0'..='9' => {
                let x = cursor;
                let y = bottom;
                let w = digit_w;
                let h = digit_h;
                let t = stroke;
                let half = h / 2.0;
                let v_inset = 0.22f64;
                let h_gap = 0.24f64;
                let h_len = w - 2.0 * t - 2.0 * h_gap;
                let h_x = x + t + h_gap;
                let bits = digit_segments(ch);
                // 上横 a
                if bits & 0b0000_0001 != 0 {
                    push_seg(&mut ops, h_x, y + h - t, h_len, t);
                }
                // 右上竖 b
                if bits & 0b0000_0010 != 0 {
                    push_seg(&mut ops, x + w - t, y + half + v_inset, t, half - t - v_inset);
                }
                // 右下竖 c
                if bits & 0b0000_0100 != 0 {
                    push_seg(&mut ops, x + w - t, y + t, t, half - t - v_inset);
                }
                // 下横 d
                if bits & 0b0000_1000 != 0 {
                    push_seg(&mut ops, h_x, y, h_len, t);
                }
                // 左下竖 e
                if bits & 0b0001_0000 != 0 {
                    push_seg(&mut ops, x, y + t, t, half - t - v_inset);
                }
                // 左上竖 f
                if bits & 0b0010_0000 != 0 {
                    push_seg(&mut ops, x, y + half + v_inset, t, half - t - v_inset);
                }
                // 中横 g
                if bits & 0b0100_0000 != 0 {
                    push_seg(&mut ops, h_x, mid_y, h_len, t);
                }
                cursor += digit_w + gap;
            }
            _ => {}
        }
    }
    ops.push_str("Q\n");
    ops
}

/// 给已有 PDF 追加页脚页码，返回写入的页码数量。
pub fn add_page_numbers(path: &Path) -> Result<usize, String> {
    let data = fs::read(path).map_err(|e| format!("读取 PDF 失败：{e}"))?;

    // 找最后一个 startxref
    let tail_start = data.len().saturating_sub(4096);
    let sx_pos = find_bytes_last(&data[tail_start..], b"startxref")
        .map(|p| p + tail_start)
        .ok_or_else(|| "找不到 startxref".to_string())?;
    let after_sx = find_bytes(&data, b"\n", sx_pos).unwrap_or(sx_pos) + 1;
    let before_eof = find_bytes(&data, b"%%EOF", after_sx).unwrap_or(data.len().min(after_sx + 64));
    let xref_offset_str = std::str::from_utf8(&data[after_sx..before_eof]).unwrap_or("").trim();
    let old_xref_offset = xref_offset_str
        .parse::<usize>()
        .map_err(|_| "startxref 数值无效".to_string())?;
    if old_xref_offset >= data.len() || !data[old_xref_offset..].starts_with(b"xref") {
        return Err("PDF 不是经典 xref 结构，跳过页码".to_string());
    }

    let offsets = parse_xref_table(&data, old_xref_offset)?;

    // 解析 trailer 里的 Root / Info / Size
    let trailer_marker = b"trailer";
    let trailer_pos = find_bytes(&data, trailer_marker, old_xref_offset)
        .ok_or_else(|| "找不到 trailer".to_string())?;
    let trailer_dict_start = find_bytes(&data, b"<<", trailer_pos + trailer_marker.len())
        .ok_or_else(|| "trailer 缺少字典".to_string())?;
    let trailer_end = find_bytes(&data, b"startxref", trailer_dict_start).unwrap_or(data.len());
    let trailer_text = std::str::from_utf8(&data[trailer_dict_start..trailer_end])
        .map_err(|_| "trailer 不是有效文本".to_string())?
        .trim();
    let trailer_close = dict_end(trailer_text, 0).ok_or_else(|| "trailer 字典不完整".to_string())?;
    let trailer_dict = &trailer_text[..trailer_close];
    let root_num = extract_ref_after(trailer_dict, "/Root").ok_or_else(|| "trailer 缺少 Root".to_string())?;
    let info_ref = extract_ref_after(trailer_dict, "/Info");
    let old_size = {
        let key = "/Size";
        let pos = trailer_dict.find(key).ok_or_else(|| "trailer 缺少 Size".to_string())?;
        let num: String = trailer_dict[pos + key.len()..]
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        num.parse::<u32>().map_err(|_| "trailer Size 无效".to_string())?
    };

    // 页面顺序
    let catalog = read_dict_object(&data, &offsets, root_num)?;
    let pages_root = extract_ref_after(&catalog, "/Pages").ok_or_else(|| "目录缺少 Pages".to_string())?;
    let mut page_ids = Vec::new();
    collect_pages(&data, &offsets, pages_root, 0, &mut page_ids)?;
    if page_ids.is_empty() {
        return Err("未找到页面对象".to_string());
    }
    let page_count = page_ids.len();

    let mut next_id = old_size.max(offsets.keys().next_back().copied().unwrap_or(0) + 1);
    let mut new_objects: Vec<(u32, Vec<u8>)> = Vec::new();

    for (idx, page_num) in page_ids.iter().enumerate() {
        let page_dict = read_dict_object(&data, &offsets, *page_num)?;
        let (x0, y0, x1, _y1) = parse_media_box(&page_dict).unwrap_or((0.0, 0.0, 595.28, 841.89));
        let page_w = (x1 - x0).abs();
        let stream_content = page_number_stream(idx, x0, y0, page_w);
        let stream_id = next_id;
        next_id += 1;
        let stream_obj = format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream_content.len(),
            stream_content
        );
        new_objects.push((stream_id, stream_obj.into_bytes()));

        let patched = patch_page_contents(&page_dict, stream_id, &data, &offsets)?;
        new_objects.push((*page_num, patched.into_bytes()));
    }

    // 追加增量更新对象
    let mut buf = data;
    let mut changed: BTreeMap<u32, u64> = BTreeMap::new();
    for (id, body) in &new_objects {
        let offset = buf.len() as u64;
        changed.insert(*id, offset);
        buf.extend_from_slice(format!("{} 0 obj\n", id).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }

    // 新 xref 表（按对象号分连续子段）
    let new_xref_offset = buf.len();
    buf.extend_from_slice(b"xref\n");
    let ids: Vec<u32> = changed.keys().copied().collect();
    let mut i = 0usize;
    while i < ids.len() {
        let start = ids[i];
        let mut end = start;
        let mut j = i + 1;
        while j < ids.len() && ids[j] == end + 1 {
            end = ids[j];
            j += 1;
        }
        let count = end - start + 1;
        buf.extend_from_slice(format!("{} {}\n", start, count).as_bytes());
        for id in &ids[i..j] {
            let offset = changed[id];
            buf.extend_from_slice(format!("{:010} 00000 n \n", offset).as_bytes());
        }
        i = j;
    }
    let new_size = next_id.max(old_size);
    let mut trailer = format!("/Size {}\n/Root {} 0 R\n", new_size, root_num);
    if let Some(info) = info_ref {
        trailer.push_str(&format!("/Info {} 0 R\n", info));
    }
    trailer.push_str(&format!("/Prev {}\n", old_xref_offset));
    buf.extend_from_slice(b"trailer\n<<");
    buf.extend_from_slice(trailer.as_bytes());
    buf.extend_from_slice(b">>\nstartxref\n");
    buf.extend_from_slice(new_xref_offset.to_string().as_bytes());
    buf.extend_from_slice(b"\n%%EOF\n");

    fs::write(path, &buf).map_err(|e| format!("写入 PDF 失败：{e}"))?;
    Ok(page_count)
}
