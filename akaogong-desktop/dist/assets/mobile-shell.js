/* 移动端会话模式标记：进入做题/模考/错题复习页时给 <html> 加类名，隐藏顶部导航以腾出空间 */
(function () {
  var root = document.documentElement;
  var scheduled = false;

  function sync() {
    var inSession = !!document.querySelector('.practice-session-page');
    root.classList.toggle('kg-session-mode', inSession);
  }

  function schedule() {
    if (scheduled) return;
    scheduled = true;
    window.requestAnimationFrame(function () {
      scheduled = false;
      sync();
    });
  }

  new MutationObserver(schedule).observe(document.documentElement, {
    childList: true,
    subtree: true
  });
  window.addEventListener('popstate', schedule);
  window.addEventListener('hashchange', schedule);

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', sync);
  } else {
    sync();
  }
})();
