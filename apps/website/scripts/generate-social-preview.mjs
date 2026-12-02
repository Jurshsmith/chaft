import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import sharp from "sharp";

const websiteRoot = dirname(dirname(fileURLToPath(import.meta.url)));
const markPath = join(
  websiteRoot,
  "..",
  "desktop-qt",
  "resources",
  "branding",
  "chaft-mark.png",
);
const outputPath = join(websiteRoot, "public", "og-chaft-v3.png");
const mark = await sharp(markPath)
  .resize(56, 56, { fit: "contain" })
  .png()
  .toBuffer();

const artwork = Buffer.from(`
  <svg width="1200" height="630" viewBox="0 0 1200 630"
       xmlns="http://www.w3.org/2000/svg">
    <defs>
      <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0%" stop-color="#f3f5f8"/>
        <stop offset="48%" stop-color="#ffffff"/>
        <stop offset="100%" stop-color="#e8eff7"/>
      </linearGradient>
      <radialGradient id="cobaltHalo" cx="0.82" cy="0.22" r="0.46">
        <stop offset="0%" stop-color="#2452b2" stop-opacity="0.14"/>
        <stop offset="100%" stop-color="#2452b2" stop-opacity="0"/>
      </radialGradient>
      <linearGradient id="accentRule" x1="0" y1="0" x2="1" y2="0">
        <stop offset="0%" stop-color="#1d4696"/>
        <stop offset="100%" stop-color="#78b7ec"/>
      </linearGradient>
      <filter id="shadow" x="-16%" y="-14%" width="136%" height="142%">
        <feDropShadow dx="0" dy="22" stdDeviation="24" flood-color="#0b0e14" flood-opacity="0.22"/>
        <feDropShadow dx="0" dy="4" stdDeviation="6" flood-color="#0b0e14" flood-opacity="0.10"/>
      </filter>
      <clipPath id="winClip">
        <rect x="676" y="106" width="470" height="438" rx="14"/>
      </clipPath>
    </defs>

    <!-- Cool Swiss Mist & Gallery White Canvas -->
    <rect width="1200" height="630" fill="url(#bg)"/>
    <rect width="1200" height="630" fill="url(#cobaltHalo)"/>
    <rect x="0" y="0" width="1200" height="5" fill="url(#accentRule)"/>

    <!-- Brand Lockup -->
    <text x="130" y="88" fill="#0e131d"
          font-family="Helvetica Neue, Arial, sans-serif" font-size="40"
          font-weight="700" letter-spacing="-2.0">chaft</text>

    <!-- Kicker -->
    <circle cx="64" cy="166" r="5" fill="#1d4696"/>
    <text x="82" y="172" fill="#1d4696"
          font-family="Menlo, Monaco, Courier New, monospace" font-size="14"
          font-weight="700" letter-spacing="2.0">OPEN-SOURCE DESKTOP CHAT · MACOS</text>

    <!-- Headline -->
    <text x="58" y="254" fill="#0e131d"
          font-family="Helvetica Neue, Arial, sans-serif" font-size="56"
          font-weight="600" letter-spacing="-2.4">Team chat without a</text>
    <text x="58" y="318" fill="#0e131d"
          font-family="Helvetica Neue, Arial, sans-serif" font-size="56"
          font-weight="600" letter-spacing="-2.4">central server.</text>

    <!-- Subcopy -->
    <text x="60" y="382" fill="#4b5669"
          font-family="Helvetica Neue, Arial, sans-serif" font-size="22">
      Encrypted local history on every teammate's Mac.
    </text>
    <text x="60" y="416" fill="#4b5669"
          font-family="Helvetica Neue, Arial, sans-serif" font-size="22">
      Direct sync between authorized devices.
    </text>

    <!-- Status Pill -->
    <rect x="58" y="474" width="474" height="46" rx="6" fill="#0b0e14"/>
    <circle cx="82" cy="497" r="5" fill="#78b7ec"/>
    <text x="100" y="503" fill="#ffffff"
          font-family="Menlo, Monaco, Courier New, monospace" font-size="13"
          font-weight="700" letter-spacing="1.4">APPLE NOTARIZED · E2E ENCRYPTED · AGPL-3.0</text>
    <text x="59" y="568" fill="#1d4696"
          font-family="Menlo, Monaco, Courier New, monospace" font-size="16"
          font-weight="700" letter-spacing="2.4">CHAFT.AI</text>

    <!-- Midnight Obsidian & Swiss Cobalt macOS Desktop Window -->
    <g filter="url(#shadow)">
      <rect x="676" y="106" width="470" height="438" rx="14" fill="#0b0e14"/>
      <g clip-path="url(#winClip)">
      <rect x="676" y="106" width="470" height="50" fill="#131822"/>
      <line x1="676" y1="156" x2="1146" y2="156" stroke="#232d40"/>
      <circle cx="700" cy="131" r="5" fill="#eb6b5e"/>
      <circle cx="718" cy="131" r="5" fill="#e9bb4b"/>
      <circle cx="736" cy="131" r="5" fill="#63b967"/>
      <text x="896" y="136" fill="#b6c0d1" text-anchor="middle"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="500">northwind-lab · Chaft</text>
      <circle cx="1064" cy="131" r="4.5" fill="#78b7ec"/>
      <text x="1076" y="136" fill="#78b7ec"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="11">3 Macs</text>

      <!-- Sidebar -->
      <rect x="676" y="156" width="136" height="388" fill="#0f141e"/>
      <line x1="812" y1="156" x2="812" y2="544" stroke="#232d40"/>

      <rect x="692" y="176" width="32" height="32" rx="7" fill="#1d4696"/>
      <text x="708" y="198" fill="#ffffff" text-anchor="middle"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="15" font-weight="700">N</text>
      <text x="734" y="190" fill="#ffffff"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600">northwind</text>
      <text x="734" y="206" fill="#8292ab"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="10">On-device</text>

      <rect x="692" y="226" width="104" height="30" rx="6" fill="#151c29" stroke="#273248"/>
      <text x="704" y="246" fill="#8292ab"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="11">⌘K Search</text>

      <text x="694" y="286" fill="#6f809b"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="10" letter-spacing="1.0">ROOMS</text>
      <rect x="688" y="298" width="112" height="32" rx="6" fill="#2452b2"/>
      <text x="698" y="319" fill="#ffffff"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600"># product</text>
      <text x="698" y="352" fill="#9fb0c9"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12"># engineering</text>
      <text x="698" y="382" fill="#9fb0c9"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12"># releases</text>

      <!-- Active Thread Header -->
      <line x1="812" y1="214" x2="1146" y2="214" stroke="#232d40"/>
      <text x="832" y="186" fill="#ffffff"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="15" font-weight="600"># product</text>
      <text x="832" y="204" fill="#8292ab"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="10">Local history verified</text>

      <!-- Messages -->
      <rect x="832" y="238" width="30" height="30" rx="15" fill="#1d4696"/>
      <text x="847" y="258" fill="#ffffff" text-anchor="middle"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600">M</text>
      <text x="874" y="250" fill="#ffffff"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600">Maya</text>
      <text x="912" y="250" fill="#7787a1"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="10">10:42</text>
      <text x="874" y="269" fill="#d7e0ee"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="11.5">Apple notarization cleared. Ready to ship?</text>

      <rect x="832" y="302" width="30" height="30" rx="15" fill="#2c3e5e"/>
      <text x="847" y="322" fill="#d4e7fb" text-anchor="middle"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600">Y</text>
      <text x="874" y="314" fill="#ffffff"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600">You</text>
      <text x="904" y="314" fill="#7787a1"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="10">10:43</text>
      <text x="874" y="333" fill="#d7e0ee"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="11.5">Encrypted before sync and pushing directly.</text>

      <!-- Encrypted Attachment Card -->
      <rect x="874" y="348" width="256" height="56" rx="8" fill="#131a29" stroke="#2c3d5e"/>
      <rect x="888" y="361" width="30" height="30" rx="6" fill="#1d4696"/>
      <text x="903" y="381" fill="#ffffff" text-anchor="middle"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="10" font-weight="700">MD</text>
      <text x="929" y="372" fill="#ffffff"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="11.5" font-weight="600">release-note.md</text>
      <text x="929" y="389" fill="#8ea1be"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="9.5">18 KB · E2E encrypted · Verified</text>

      <!-- Second reply -->
      <rect x="832" y="424" width="30" height="30" rx="15" fill="#22304a"/>
      <text x="847" y="444" fill="#9bc7f4" text-anchor="middle"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600">D</text>
      <text x="874" y="436" fill="#ffffff"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="12" font-weight="600">Devon</text>
      <text x="916" y="436" fill="#7787a1"
            font-family="Menlo, Monaco, Courier New, monospace" font-size="10">10:43</text>
      <text x="874" y="455" fill="#d7e0ee"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="11.5">Got it. Already showing up in local search.</text>

      <!-- Composer -->
      <rect x="830" y="486" width="296" height="38" rx="8" fill="#131926" stroke="#27344d"/>
      <text x="845" y="510" fill="#7d8ea8"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="11.5">Message #product…</text>
      <rect x="1096" y="493" width="24" height="24" rx="5" fill="#2452b2"/>
      <text x="1108" y="509" fill="#ffffff" text-anchor="middle"
            font-family="Helvetica Neue, Arial, sans-serif" font-size="13" font-weight="700">↑</text>
      </g>
      <rect x="676" y="106" width="470" height="438" rx="14" fill="none" stroke="#243047" stroke-width="1.5"/>
    </g>
  </svg>
`);

await sharp({
  create: {
    width: 1200,
    height: 630,
    channels: 4,
    background: "#f3f5f8",
  },
})
  .composite([
    { input: artwork, left: 0, top: 0 },
    { input: mark, left: 56, top: 44, blend: "over" },
  ])
  .png({ compressionLevel: 9 })
  .toFile(outputPath);

process.stdout.write(`generated ${outputPath}\n`);
