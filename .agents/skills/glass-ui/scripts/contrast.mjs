// WCAG 2.1 contrast checker for Tidemark Deep-water instrument glass tokens.
// Composites translucent glass scrims over worst-case white (#FFFFFF) and
// dark base (--ink-0 #070B10) backdrops, then evaluates foreground token ratios.

const lin = (c) => {
  const s = c / 255;
  return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
};

const luminance = ([r, g, b]) =>
  0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);

const ratio = (a, b) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

const over = (fg, alpha, bg) =>
  fg.map((v, i) => Math.round(v * alpha + bg[i] * (1 - alpha)));

const parseHex = (hex) => {
  const clean = hex.replace('#', '');
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
};

const backdrops = [
  { name: 'white (#FFFFFF)', rgb: parseHex('#FFFFFF') },
  { name: '--ink-0 (#070B10)', rgb: parseHex('#070B10') },
];

const glassLayers = [
  { name: '--glass-1 (0.82)', rgb: [16, 26, 34], alpha: 0.82 },
  { name: '--glass-2 (0.90)', rgb: [20, 32, 42], alpha: 0.90 },
];

const foregrounds = [
  { name: '--text-1', hex: '#E9F3F6', minRatio: 4.5, kind: 'body' },
  { name: '--text-2', hex: '#A9BEC7', minRatio: 4.5, kind: 'body' },
  { name: '--tide', hex: '#3DD6C6', minRatio: 3.0, kind: 'large/ui' },
  { name: '--warn', hex: '#F2B14C', minRatio: 3.0, kind: 'large/ui' },
  { name: '--alert', hex: '#FF7A6B', minRatio: 3.0, kind: 'large/ui' },
  { name: '--ok', hex: '#7BE0A4', minRatio: 3.0, kind: 'large/ui' },
];

let failures = 0;

console.log('Tidemark WCAG 2.1 Glass Contrast Report');
console.log('=======================================');

for (const backdrop of backdrops) {
  for (const layer of glassLayers) {
    const surface = over(layer.rgb, layer.alpha, backdrop.rgb);
    console.log(`\nSurface: ${layer.name} over ${backdrop.name} -> rgb(${surface.join(', ')})`);
    for (const fg of foregrounds) {
      const r = ratio(parseHex(fg.hex), surface);
      const pass = r >= fg.minRatio;
      if (!pass) failures += 1;
      const status = pass ? 'PASS' : 'FAIL';
      console.log(
        `  ${status}  ${fg.name.padEnd(8)} (${fg.hex})  ${r.toFixed(2)}:1  [min ${fg.minRatio.toFixed(1)}:1 ${fg.kind}]`
      );
    }
  }
}

console.log(`\nSummary: ${failures} failing pair(s).`);
if (failures > 0) {
  console.log('Action: Raise glass scrim opacity rather than changing text color.');
  process.exitCode = 1;
}
