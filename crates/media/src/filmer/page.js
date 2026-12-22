// The page's own faults at the time it is held at, from its layout. Run by
// Bardo through the protocol, on the settled page; the page's scripts are
// off. What it gives is data: every text in it is the page's.
(held, left, top, right, bottom, settled) => {
  const findings = [];
  const add = (kind, more) => findings.push({ kind, ...more });
  const seen = node => {
    for (let at = node; at && at.nodeType === 1; at = at.parentElement)
      if (parseFloat(getComputedStyle(at).opacity) < 0.05) return false;
    return getComputedStyle(node).visibility !== "hidden";
  };
  const words = node => node.data.trim().replace(/\s+/g, " ");
  const written = holder => {
    const found = [];
    const walker = document.createTreeWalker(holder, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const node = walker.currentNode;
      if (words(node) && !node.parentElement.closest("style, title")) found.push(node);
    }
    return found;
  };
  const drawn = [];
  for (const node of written(document.body)) {
    const text = words(node);
    const holder = node.parentElement;
    if (!seen(holder)) continue;
    const svg = holder instanceof SVGElement;
    const range = document.createRange();
    range.selectNodeContents(node);
    // A line at a time: the box around text that wraps covers what stands
    // beside its last line.
    const lines = (svg ? [holder.getBoundingClientRect()] : [...range.getClientRects()])
      .filter(box => box.width && box.height)
      .map(box => {
        // Line boxes are taller than letters: keep the middle.
        const trim = box.height * 0.22;
        return { left: box.left, right: box.right, top: box.top + trim, bottom: box.bottom - trim };
      })
      // Text that has left the frame is not on screen to be read.
      .filter(box => box.right > 0 && box.bottom > 0 && box.left < innerWidth && box.top < innerHeight);
    if (!lines.length) continue;
    if (lines.some(box => box.left < left - 2 || box.top < top - 2 ||
                          box.right > right + 2 || box.bottom > bottom + 2))
      add("outside", { text });
    // As seen on screen: a drawing or a box may be scaled.
    const matrix = holder instanceof SVGGraphicsElement && holder.getScreenCTM();
    const scale = matrix ? Math.hypot(matrix.b, matrix.d)
      : holder.offsetHeight ? holder.getBoundingClientRect().height / holder.offsetHeight : 1;
    const size = parseFloat(getComputedStyle(holder).fontSize) * scale;
    if (size < 33.5) add("small", { text, pixels: Math.round(size) });
    drawn.push({ text, holder, svg, lines });
  }
  for (let one = 0; one < drawn.length; one++)
    for (let two = one + 1; two < drawn.length; two++) {
      const a = drawn[one], b = drawn[two];
      // A piece of an SVG text is measured inside the whole of it.
      if (a.svg && b.svg && (a.holder.contains(b.holder) || b.holder.contains(a.holder))) continue;
      if (a.lines.some(p => b.lines.some(q =>
        Math.min(p.right, q.right) - Math.max(p.left, q.left) > 4 &&
        Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top) > 4)))
        add("over", { text: a.text, other: b.text });
    }
  for (const one of held) {
    const ends = one.effect.getComputedTiming().endTime;
    const target = one.effect.target;
    if (Number.isFinite(ends)) {
      if (ends > settled + 1)
        add("late", { animation: one.animationName, milliseconds: Math.round(Math.min(ends, 1e12)) });
    } else if (target && !one.effect.pseudoElement) {
      const [first] = written(target);
      if (first) add("endless", { animation: one.animationName, text: words(first) });
    }
  }
  // Where text is, by place among the body and all in it.
  const all = [document.body, ...document.body.querySelectorAll("*")];
  const holders = [];
  all.forEach((node, index) => {
    if (!node.closest("style, title") &&
        [...node.childNodes].some(child => child.nodeType === 3 && words(child)))
      holders.push(index);
  });
  return { findings, holders };
}
