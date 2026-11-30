(() => {
  const pg = document.getElementById('pg');
  if (!pg) return;

  const detail = document.getElementById('pg-detail');
  if (detail) {
    pg.querySelectorAll('.blk').forEach((el) => {
      el.addEventListener('mouseenter', () => {
        const s = el.dataset;
        detail.innerHTML = '<b>' + s.block + '</b> · ' + s.kind + '<br>' + s.what +
                           '<br><span class="mono">' + s.file + '</span>';
      });
    });
  }

  const nav = Array.from(pg.querySelectorAll('.topbar nav a'));
  const links = Array.from(pg.querySelectorAll('.topbar a'));
  const target = (a) => document.getElementById(a.getAttribute('href').slice(1));

  links.forEach((a) => {
    a.addEventListener('click', (e) => {
      const section = target(a);
      if (!section) return;
      e.preventDefault();
      section.scrollIntoView({ behavior: 'smooth', block: 'start' });
      history.replaceState(null, '', a.getAttribute('href'));
      if (nav.includes(a)) nav.forEach((l) => l.classList.toggle('on', l === a));
    });
  });

  // Spy on the heading bands: a section goes active when its band crosses the bar.
  const sections = nav.map(target).filter(Boolean);
  const bar = pg.querySelector('.topbar');
  let queued = false;
  const mark = () => {
    queued = false;
    const line = (bar ? bar.offsetHeight : 0) + 24;
    let current = sections[0] || null;
    sections.forEach((section) => {
      if (section.getBoundingClientRect().top <= line) current = section;
    });
    if (!current) return;
    const href = '#' + current.id;
    nav.forEach((l) => l.classList.toggle('on', l.getAttribute('href') === href));
  };
  const onScroll = () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(mark);
  };
  window.addEventListener('scroll', onScroll, { passive: true });
  // Capture catches scrolls from any inner container, not only the window.
  document.addEventListener('scroll', onScroll, { passive: true, capture: true });
  window.addEventListener('resize', onScroll);
  mark();
})();
