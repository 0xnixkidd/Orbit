// A small spatial navigator for public video thumbnails. Never automate
// sign-in, dialogs, purchases or form submission. Normal keyboard and mouse
// interaction stays with YouTube.
(key => {
  if (!['www.youtube.com','m.youtube.com','youtube.com'].includes(location.hostname)) return;
  if (document.querySelector('dialog[open], [role="dialog"][aria-modal="true"]:not([hidden])')) return;
  const video = document.querySelector('video');
  if (video && (location.pathname === '/watch' || location.pathname.startsWith('/shorts/'))) {
    if (key === 'play') video.paused ? video.play().catch(() => {}) : video.pause();
    else if (key === 'left' || key === 'right') video.currentTime += key === 'left' ? -10 : 10;
    else video.volume = Math.min(1, Math.max(0, video.volume + (key === 'up' ? .05 : -.05)));
    return;
  }
  const previous = document.querySelector('[data-orbit-focus]');
  const links = [...document.querySelectorAll('a[href^="/watch?"], a[href^="/shorts/"]')]
    .filter(a => a.querySelector('img') && a.offsetWidth >= 80 && a.offsetHeight >= 50);
  if (!links.length) {
    if (key === 'up' || key === 'down') window.scrollBy(0, key === 'up' ? -350 : 350);
    return;
  }
  const center = a => {
    const r = a.getBoundingClientRect();
    return { x: r.left + r.width/2, y: r.top + r.height/2 };
  };
  let next;
  if (!previous || !links.includes(previous)) {
    next = links.find(a => center(a).y > 64 && center(a).y < innerHeight) || links[0];
  } else if (key === 'play') {
    previous.click();
    return;
  } else {
    const pos = center(previous);
    const horizontal = key === 'left' || key === 'right';
    const sign = key === 'up' || key === 'left' ? -1 : 1;
    let best = Infinity;
    for (const a of links) {
      const p = center(a);
      const dx = p.x - pos.x, dy = p.y - pos.y;
      const distance = (horizontal ? dx : dy) * sign;
      const score = distance + 3 * Math.abs(horizontal ? dy : dx);
      if (distance > 30 && score < best) {
        next = a;
        best = score;
      }
    }
  }
  if (!next) return;
  if (previous) {
    previous.style.outline = previous.dataset.orbitFocus;
    previous.removeAttribute('data-orbit-focus');
  }
  next.dataset.orbitFocus = next.style.outline;
  next.style.outline = '4px solid #a3dfff';
  next.focus({ preventScroll:true });
  next.scrollIntoView({ block:'center', inline:'nearest' });
})
