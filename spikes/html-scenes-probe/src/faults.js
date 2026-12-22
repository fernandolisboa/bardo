(left, top, right, bottom, settled) => {
  const faults = [];
  const boxes = [];
  const shown = node => {
    for (let at = node; at && at.nodeType === 1; at = at.parentElement)
      if (parseFloat(getComputedStyle(at).opacity) < 0.05) return false;
    return getComputedStyle(node).visibility !== "hidden";
  };
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const text = walker.currentNode.data.trim();
    const holder = walker.currentNode.parentElement;
    if (!text || holder.closest("style") || !shown(holder)) continue;
    const range = document.createRange();
    range.selectNodeContents(walker.currentNode);
    let box = range.getBoundingClientRect();
    if (holder instanceof SVGElement) box = holder.getBoundingClientRect();
    if (!box.width || !box.height) continue;
    // Line boxes are taller than letters: keep the middle of the box.
    const trim = box.height * 0.22;
    box = { left: box.left, right: box.right, width: box.width, top: box.top + trim, bottom: box.bottom - trim };
    // Text that has left the frame is not on screen to be read.
    if (box.right < 0 || box.bottom < 0 || box.left > innerWidth || box.top > innerHeight) continue;
    if (box.left < left - 2 || box.top < top - 2 || box.right > right + 2 || box.bottom > bottom + 2)
      faults.push(`outside the room: "${text}" at ${[box.left, box.top, box.right, box.bottom].map(Math.round)}`);
    // As seen on screen: a drawing or a box may be scaled.
    const drawn = holder instanceof SVGGraphicsElement && holder.getScreenCTM();
    const scale = drawn ? Math.hypot(drawn.b, drawn.d)
      : holder.offsetWidth ? holder.getBoundingClientRect().width / holder.offsetWidth : 1;
    const size = parseFloat(getComputedStyle(holder).fontSize) * scale;
    if (size < 33.5) faults.push(`small text: "${text}" at ${Math.round(size)} px`);
    boxes.push({ text, ...box });
  }
  for (let one = 0; one < boxes.length; one++)
    for (let two = one + 1; two < boxes.length; two++) {
      const a = boxes[one], b = boxes[two];
      if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 4 &&
          Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 4)
        faults.push(`text over text: "${a.text}" and "${b.text}"`);
    }
  for (const one of held) {
    const timing = one.effect.getComputedTiming();
    if (Number.isFinite(timing.endTime) && timing.endTime > settled * 1000 + 1)
      faults.push(`not settled: ${one.animationName} ends at ${Math.round(timing.endTime)} ms`);
  }
  return [...new Set(faults)];
}
