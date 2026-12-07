export type FlagSpec =
  | { kind: 'bands'; dir: 'h' | 'v'; colors: string[] }
  | { kind: 'cross'; colors: string[]; cross: string }
  | { kind: 'svg'; viewBox: string; body: string }

const VIEW = '0 0 60 45'

export const FLAGS: Record<string, FlagSpec> = {
  at: { kind: 'bands', dir: 'h', colors: ['#ed2939', '#fff', '#ed2939'] },
  au: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#012169"/><rect width="30" height="22.5" fill="#012169"/><path d="M0.00 0.00 30.00 22.50" stroke="#fff" stroke-width="2.52"/><path d="M30.00 0.00 0.00 22.50" stroke="#fff" stroke-width="2.52"/><path d="M0.00 0.00 30.00 22.50" stroke="#c8102e" stroke-width="1.05"/><path d="M30.00 0.00 0.00 22.50" stroke="#c8102e" stroke-width="1.05"/><rect x="12.00" y="0" width="6" height="22.5" fill="#fff"/><rect x="0" y="8.25" width="30" height="6" fill="#fff"/><rect x="13.10" y="0" width="3.8" height="22.5" fill="#c8102e"/><rect x="0" y="9.35" width="30" height="3.8" fill="#c8102e"/><polygon points="15.00,28.20 15.94,31.05 18.75,30.01 17.11,32.52 19.68,34.07 16.69,34.35 17.08,37.32 15.00,35.16 12.92,37.32 13.31,34.35 10.32,34.07 12.89,32.52 11.25,30.01 14.06,31.05" fill="#fff"/><polygon points="47.00,9.30 47.53,10.91 49.11,10.32 48.18,11.73 49.63,12.60 47.95,12.76 48.17,14.43 47.00,13.21 45.83,14.43 46.05,12.76 44.37,12.60 45.82,11.73 44.89,10.32 46.47,10.91" fill="#fff"/><polygon points="53.00,17.70 53.45,19.07 54.80,18.57 54.01,19.77 55.24,20.51 53.81,20.65 54.00,22.07 53.00,21.04 52.00,22.07 52.19,20.65 50.76,20.51 51.99,19.77 51.20,18.57 52.55,19.07" fill="#fff"/><polygon points="47.00,25.30 47.53,26.91 49.11,26.32 48.18,27.73 49.63,28.60 47.95,28.76 48.17,30.43 47.00,29.21 45.83,30.43 46.05,28.76 44.37,28.60 45.82,27.73 44.89,26.32 46.47,26.91" fill="#fff"/><polygon points="41.00,17.90 41.41,19.15 42.64,18.69 41.92,19.79 43.05,20.47 41.74,20.59 41.91,21.89 41.00,20.95 40.09,21.89 40.26,20.59 38.95,20.47 40.08,19.79 39.36,18.69 40.59,19.15" fill="#fff"/><polygon points="50.00,34.50 50.29,35.39 51.17,35.06 50.66,35.85 51.46,36.33 50.53,36.42 50.65,37.35 50.00,36.67 49.35,37.35 49.47,36.42 48.54,36.33 49.34,35.85 48.83,35.06 49.71,35.39" fill="#fff"/>',
  },
  be: { kind: 'bands', dir: 'v', colors: ['#000', '#fdda24', '#ef3340'] },
  bg: { kind: 'bands', dir: 'h', colors: ['#fff', '#00966e', '#d62612'] },
  br: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#009c3b"/><path d="M30 7 52 22.5 30 38 8 22.5Z" fill="#ffdf00"/><circle cx="30" cy="22.5" r="8.6" fill="#002776"/><path d="M21.92 19.56Q30 16.5 38.08 25.44" fill="none" stroke="#fff" stroke-width="2.4"/>',
  },
  ca: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#fff"/><rect width="15" height="45" fill="#d80621"/><rect x="45" width="15" height="45" fill="#d80621"/><path transform="translate(13.8 9.4) scale(1.35)" fill="#d80621" d="M12 0 13.6 5.2 17.2 3.4 16 8 19.6 7.2 21.6 12.4 16.4 12.4 17.4 15.2 13.2 14.6 13.2 19.4 10.8 19.4 10.8 14.6 6.6 15.2 7.6 12.4 2.4 12.4 4.4 7.2 8 8 6.8 3.4 10.4 5.2Z"/>',
  },
  ch: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#d52b1e"/><rect x="25.8" y="8.5" width="8.4" height="28" fill="#fff"/><rect x="16" y="18.3" width="28" height="8.4" fill="#fff"/>',
  },
  cn: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#de2910"/><polygon points="11.00,4.50 12.46,8.99 17.18,8.99 13.36,11.77 14.82,16.26 11.00,13.48 7.18,16.26 8.64,11.77 4.82,8.99 9.54,8.99" fill="#ffde00"/><polygon points="20.66,5.85 22.00,4.46 21.09,2.76 22.82,3.60 24.16,2.22 23.89,4.12 25.62,4.97 23.73,5.30 23.46,7.21 22.56,5.51" fill="#ffde00"/><polygon points="25.36,9.48 27.12,8.69 26.92,6.78 28.21,8.21 29.97,7.43 29.01,9.09 30.30,10.52 28.41,10.12 27.45,11.79 27.25,9.88" fill="#ffde00"/><polygon points="25.46,15.25 27.38,15.20 27.93,13.35 28.57,15.16 30.50,15.11 28.97,16.29 29.62,18.10 28.03,17.01 26.50,18.19 27.05,16.34" fill="#ffde00"/><polygon points="20.93,18.94 22.73,19.62 23.93,18.12 23.85,20.04 25.65,20.72 23.79,21.23 23.70,23.16 22.64,21.55 20.79,22.06 21.99,20.55" fill="#ffde00"/>',
  },
  cz: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="22.5" fill="#fff"/><rect y="22.5" width="60" height="22.5" fill="#d7141a"/><path d="M0 0 30 22.5 0 45Z" fill="#11457e"/>',
  },
  de: { kind: 'bands', dir: 'h', colors: ['#000', '#dd0000', '#ffce00'] },
  dk: { kind: 'cross', colors: ['#c8102e'], cross: '#fff' },
  ee: { kind: 'bands', dir: 'h', colors: ['#0072ce', '#000', '#fff'] },
  es: { kind: 'bands', dir: 'h', colors: ['#aa151b', '#f1bf00', '#aa151b'] },
  fi: { kind: 'cross', colors: ['#fff'], cross: '#002f6c' },
  fr: { kind: 'bands', dir: 'v', colors: ['#0055a4', '#fff', '#ef4135'] },
  gb: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#012169"/><path d="M0.00 0.00 60.00 45.00" stroke="#fff" stroke-width="9"/><path d="M60.00 0.00 0.00 45.00" stroke="#fff" stroke-width="9"/><path d="M0.00 0.00 60.00 45.00" stroke="#c8102e" stroke-width="3.6"/><path d="M60.00 0.00 0.00 45.00" stroke="#c8102e" stroke-width="3.6"/><rect x="22.5" width="15" height="45" fill="#fff"/><rect y="15" width="60" height="15" fill="#fff"/><rect x="25.5" width="9" height="45" fill="#c8102e"/><rect y="18" width="60" height="9" fill="#c8102e"/>',
  },
  gr: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#fff"/><rect y="0" width="60" height="5" fill="#0d5eaf"/><rect y="10" width="60" height="5" fill="#0d5eaf"/><rect y="20" width="60" height="5" fill="#0d5eaf"/><rect y="30" width="60" height="5" fill="#0d5eaf"/><rect y="40" width="60" height="5" fill="#0d5eaf"/><rect width="22.5" height="25" fill="#0d5eaf"/><rect x="8.75" width="5" height="25" fill="#fff"/><rect y="10" width="22.5" height="5" fill="#fff"/>',
  },
  hr: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="15" fill="#ff0000"/><rect y="15" width="60" height="15" fill="#fff"/><rect y="30" width="60" height="15" fill="#171796"/><rect x="25.0" y="15.4" width="3.6" height="3.2" fill="#ff0000"/><rect x="32.2" y="15.4" width="3.6" height="3.2" fill="#ff0000"/><rect x="28.6" y="18.6" width="3.6" height="3.2" fill="#ff0000"/><rect x="25.0" y="21.8" width="3.6" height="3.2" fill="#ff0000"/><rect x="32.2" y="21.8" width="3.6" height="3.2" fill="#ff0000"/><rect x="28.6" y="25.0" width="3.6" height="3.2" fill="#ff0000"/><rect x="25" y="15.4" width="10.8" height="12.8" fill="none" stroke="#c8102e" stroke-width="0.8"/>',
  },
  hu: { kind: 'bands', dir: 'h', colors: ['#ce2939', '#fff', '#477050'] },
  ie: { kind: 'bands', dir: 'v', colors: ['#169b62', '#fff', '#ff883e'] },
  in: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="15" fill="#ff9933"/><rect y="15" width="60" height="15" fill="#fff"/><rect y="30" width="60" height="15" fill="#138808"/><circle cx="30" cy="22.5" r="6.2" fill="none" stroke="#000080" stroke-width="1.2"/><path d="M24.20 22.50 35.80 22.50" stroke="#000080" stroke-width="0.8"/><path d="M24.98 19.60 35.02 25.40" stroke="#000080" stroke-width="0.8"/><path d="M27.10 17.48 32.90 27.52" stroke="#000080" stroke-width="0.8"/><path d="M30.00 16.70 30.00 28.30" stroke="#000080" stroke-width="0.8"/><path d="M32.90 17.48 27.10 27.52" stroke="#000080" stroke-width="0.8"/><path d="M35.02 19.60 24.98 25.40" stroke="#000080" stroke-width="0.8"/>',
  },
  is: { kind: 'cross', colors: ['#02529c', '#fff'], cross: '#dc1e35' },
  it: { kind: 'bands', dir: 'v', colors: ['#009246', '#fff', '#ce2b37'] },
  jp: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#fff"/><circle cx="30" cy="22.5" r="13.5" fill="#bc002d"/>',
  },
  kr: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#fff"/><circle cx="30" cy="22.5" r="10.8" fill="#cd2e3a"/><path d="M19.2 22.5a10.8 10.8 0 0 0 21.6 0 5.4 5.4 0 0 1-10.8 0 5.4 5.4 0 0 0-10.8 0Z" fill="#0047a0"/><g transform="translate(30 22.5) rotate(315) translate(0 -16.4)" fill="#0d0d12"><rect x="-3.75" y="-3.45" width="7.5" height="1.5"/><rect x="-3.75" y="-0.75" width="7.5" height="1.5"/><rect x="-3.75" y="1.95" width="7.5" height="1.5"/></g><g transform="translate(30 22.5) rotate(45) translate(0 -16.4)" fill="#0d0d12"><rect x="-3.75" y="-3.45" width="3.1" height="1.5"/><rect x="0.65" y="-3.45" width="3.1" height="1.5"/><rect x="-3.75" y="-0.75" width="7.5" height="1.5"/><rect x="-3.75" y="1.95" width="3.1" height="1.5"/><rect x="0.65" y="1.95" width="3.1" height="1.5"/></g><g transform="translate(30 22.5) rotate(225) translate(0 -16.4)" fill="#0d0d12"><rect x="-3.75" y="-3.45" width="7.5" height="1.5"/><rect x="-3.75" y="-0.75" width="3.1" height="1.5"/><rect x="0.65" y="-0.75" width="3.1" height="1.5"/><rect x="-3.75" y="1.95" width="7.5" height="1.5"/></g><g transform="translate(30 22.5) rotate(135) translate(0 -16.4)" fill="#0d0d12"><rect x="-3.75" y="-3.45" width="3.1" height="1.5"/><rect x="0.65" y="-3.45" width="3.1" height="1.5"/><rect x="-3.75" y="-0.75" width="3.1" height="1.5"/><rect x="0.65" y="-0.75" width="3.1" height="1.5"/><rect x="-3.75" y="1.95" width="3.1" height="1.5"/><rect x="0.65" y="1.95" width="3.1" height="1.5"/></g>',
  },
  lt: { kind: 'bands', dir: 'h', colors: ['#fdb913', '#006a44', '#c1272d'] },
  lu: { kind: 'bands', dir: 'h', colors: ['#ea141d', '#fff', '#00a1de'] },
  lv: { kind: 'bands', dir: 'h', colors: ['#9e3039', '#fff', '#9e3039'] },
  mx: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="20" height="45" fill="#006847"/><rect x="20" width="20" height="45" fill="#fff"/><rect x="40" width="20" height="45" fill="#ce1126"/><circle cx="30" cy="22.5" r="4.4" fill="#8a6a37"/><circle cx="30" cy="22.5" r="2.4" fill="#4b7a3f"/>',
  },
  nl: { kind: 'bands', dir: 'h', colors: ['#ae1c28', '#fff', '#21468b'] },
  no: { kind: 'cross', colors: ['#ba0c2f', '#fff'], cross: '#00205b' },
  nz: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#012169"/><rect width="30" height="22.5" fill="#012169"/><path d="M0.00 0.00 30.00 22.50" stroke="#fff" stroke-width="2.52"/><path d="M30.00 0.00 0.00 22.50" stroke="#fff" stroke-width="2.52"/><path d="M0.00 0.00 30.00 22.50" stroke="#c8102e" stroke-width="1.05"/><path d="M30.00 0.00 0.00 22.50" stroke="#c8102e" stroke-width="1.05"/><rect x="12.00" y="0" width="6" height="22.5" fill="#fff"/><rect x="0" y="8.25" width="30" height="6" fill="#fff"/><rect x="13.10" y="0" width="3.8" height="22.5" fill="#c8102e"/><rect x="0" y="9.35" width="30" height="3.8" fill="#c8102e"/><polygon points="44.00,7.50 44.67,9.57 46.85,9.57 45.09,10.85 45.76,12.93 44.00,11.65 42.24,12.93 42.91,10.85 41.15,9.57 43.33,9.57" fill="#cc142b" stroke="#fff" stroke-width="0.7"/><polygon points="53.00,16.00 53.67,18.07 55.85,18.07 54.09,19.35 54.76,21.43 53.00,20.15 51.24,21.43 51.91,19.35 50.15,18.07 52.33,18.07" fill="#cc142b" stroke="#fff" stroke-width="0.7"/><polygon points="46.00,25.00 46.67,27.07 48.85,27.07 47.09,28.35 47.76,30.43 46.00,29.15 44.24,30.43 44.91,28.35 43.15,27.07 45.33,27.07" fill="#cc142b" stroke="#fff" stroke-width="0.7"/><polygon points="37.00,16.40 37.58,18.20 39.47,18.20 37.94,19.31 38.53,21.10 37.00,19.99 35.47,21.10 36.06,19.31 34.53,18.20 36.42,18.20" fill="#cc142b" stroke="#fff" stroke-width="0.7"/>',
  },
  pl: { kind: 'bands', dir: 'h', colors: ['#fff', '#dc143c'] },
  pt: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#da291c"/><rect width="24" height="45" fill="#046a38"/><circle cx="24" cy="22.5" r="6.2" fill="none" stroke="#ffe900" stroke-width="1.7"/><circle cx="24" cy="22.5" r="2.8" fill="#fff" stroke="#da291c" stroke-width="1"/>',
  },
  ro: { kind: 'bands', dir: 'v', colors: ['#002b7f', '#fcd116', '#ce1126'] },
  rs: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="15" fill="#c6363c"/><rect y="15" width="60" height="15" fill="#0c4076"/><rect y="30" width="60" height="15" fill="#fff"/><path d="M24 12h12v11c0 4.6-6 7.6-6 7.6s-6-3-6-7.6Z" fill="#c6363c" stroke="#fff" stroke-width="0.8"/><rect x="29.2" y="14.8" width="1.6" height="11" fill="#fff"/><rect x="26.6" y="18.4" width="6.8" height="1.6" fill="#fff"/>',
  },
  se: { kind: 'cross', colors: ['#006aa7'], cross: '#fecc00' },
  sg: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#fff"/><rect width="60" height="22.5" fill="#ed2939"/><circle cx="14" cy="11.25" r="6.5" fill="#fff"/><circle cx="16.8" cy="11.25" r="5.6" fill="#ed2939"/><polygon points="25.00,5.60 25.30,6.53 26.28,6.53 25.49,7.11 25.79,8.04 25.00,7.47 24.21,8.04 24.51,7.11 23.72,6.53 24.70,6.53" fill="#fff"/><polygon points="30.37,9.50 29.58,10.08 29.88,11.01 29.09,10.44 28.30,11.01 28.60,10.08 27.81,9.50 28.79,9.50 29.09,8.57 29.39,9.50" fill="#fff"/><polygon points="28.32,15.82 27.53,15.24 26.73,15.82 27.04,14.89 26.24,14.31 27.22,14.31 27.53,13.38 27.83,14.31 28.81,14.31 28.02,14.89" fill="#fff"/><polygon points="21.68,15.82 21.98,14.89 21.19,14.31 22.17,14.31 22.47,13.38 22.78,14.31 23.76,14.31 22.96,14.89 23.27,15.82 22.47,15.24" fill="#fff"/><polygon points="19.63,9.50 20.61,9.50 20.91,8.57 21.21,9.50 22.19,9.50 21.40,10.08 21.70,11.01 20.91,10.44 20.12,11.01 20.42,10.08" fill="#fff"/>',
  },
  si: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="15" fill="#fff"/><rect y="15" width="60" height="15" fill="#005da4"/><rect y="30" width="60" height="15" fill="#ed1c24"/><path d="M18 9.5h11v9.5c0 3.4-5.5 5.6-5.5 5.6S18 22.4 18 19Z" fill="#005da4" stroke="#fff" stroke-width="0.8"/><path d="M20.6 20.4 23.5 13.9 26.4 20.4Z" fill="#fff"/>',
  },
  sk: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="15" fill="#fff"/><rect y="15" width="60" height="15" fill="#0b4ea2"/><rect y="30" width="60" height="15" fill="#ee1c25"/><path d="M19 11h13v10.5c0 3.8-6.5 6.5-6.5 6.5S19 25.3 19 21.5Z" fill="#ee1c25" stroke="#fff" stroke-width="0.8"/><rect x="24.3" y="13.6" width="2.4" height="12" fill="#fff"/><rect x="21.6" y="16.8" width="7.8" height="2.1" fill="#fff"/><rect x="21.6" y="21.6" width="7.8" height="2.1" fill="#fff"/>',
  },
  tr: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#e30a17"/><circle cx="27" cy="22.5" r="9.5" fill="#fff"/><circle cx="29.6" cy="22.5" r="7.6" fill="#e30a17"/><polygon points="40.50,17.90 41.53,21.08 44.87,21.08 42.17,23.04 43.20,26.22 40.50,24.26 37.80,26.22 38.83,23.04 36.13,21.08 39.47,21.08" fill="#fff"/>',
  },
  tw: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#fe0000"/><rect width="30" height="22.5" fill="#000095"/><circle cx="15" cy="11.25" r="5.5" fill="#fff"/><path d="M21.40 11.25 23.60 11.25" stroke="#fff" stroke-width="1.1"/><path d="M20.54 14.45 22.45 15.55" stroke="#fff" stroke-width="1.1"/><path d="M18.20 16.79 19.30 18.70" stroke="#fff" stroke-width="1.1"/><path d="M15.00 17.65 15.00 19.85" stroke="#fff" stroke-width="1.1"/><path d="M11.80 16.79 10.70 18.70" stroke="#fff" stroke-width="1.1"/><path d="M9.46 14.45 7.55 15.55" stroke="#fff" stroke-width="1.1"/><path d="M8.60 11.25 6.40 11.25" stroke="#fff" stroke-width="1.1"/><path d="M9.46 8.05 7.55 6.95" stroke="#fff" stroke-width="1.1"/><path d="M11.80 5.71 10.70 3.80" stroke="#fff" stroke-width="1.1"/><path d="M15.00 4.85 15.00 2.65" stroke="#fff" stroke-width="1.1"/><path d="M18.20 5.71 19.30 3.80" stroke="#fff" stroke-width="1.1"/><path d="M20.54 8.05 22.45 6.95" stroke="#fff" stroke-width="1.1"/>',
  },
  ua: { kind: 'bands', dir: 'h', colors: ['#0057b7', '#ffd700'] },
  us: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="45" fill="#fff"/><rect y="0.00" width="60" height="6.43" fill="#b22234"/><rect y="12.86" width="60" height="6.43" fill="#b22234"/><rect y="25.71" width="60" height="6.43" fill="#b22234"/><rect y="38.57" width="60" height="6.43" fill="#b22234"/><rect width="26" height="25.71" fill="#3c3b6e"/><polygon points="6.50,2.40 6.93,3.71 8.31,3.71 7.19,4.52 7.62,5.84 6.50,5.03 5.38,5.84 5.81,4.52 4.69,3.71 6.07,3.71" fill="#fff"/><polygon points="13.00,2.40 13.43,3.71 14.81,3.71 13.69,4.52 14.12,5.84 13.00,5.03 11.88,5.84 12.31,4.52 11.19,3.71 12.57,3.71" fill="#fff"/><polygon points="19.50,2.40 19.93,3.71 21.31,3.71 20.19,4.52 20.62,5.84 19.50,5.03 18.38,5.84 18.81,4.52 17.69,3.71 19.07,3.71" fill="#fff"/><polygon points="6.50,10.95 6.93,12.26 8.31,12.26 7.19,13.07 7.62,14.39 6.50,13.58 5.38,14.39 5.81,13.07 4.69,12.26 6.07,12.26" fill="#fff"/><polygon points="13.00,10.95 13.43,12.26 14.81,12.26 13.69,13.07 14.12,14.39 13.00,13.58 11.88,14.39 12.31,13.07 11.19,12.26 12.57,12.26" fill="#fff"/><polygon points="19.50,10.95 19.93,12.26 21.31,12.26 20.19,13.07 20.62,14.39 19.50,13.58 18.38,14.39 18.81,13.07 17.69,12.26 19.07,12.26" fill="#fff"/><polygon points="6.50,19.50 6.93,20.81 8.31,20.81 7.19,21.62 7.62,22.94 6.50,22.13 5.38,22.94 5.81,21.62 4.69,20.81 6.07,20.81" fill="#fff"/><polygon points="13.00,19.50 13.43,20.81 14.81,20.81 13.69,21.62 14.12,22.94 13.00,22.13 11.88,22.94 12.31,21.62 11.19,20.81 12.57,20.81" fill="#fff"/><polygon points="19.50,19.50 19.93,20.81 21.31,20.81 20.19,21.62 20.62,22.94 19.50,22.13 18.38,22.94 18.81,21.62 17.69,20.81 19.07,20.81" fill="#fff"/>',
  },
  za: {
    kind: 'svg',
    viewBox: VIEW,
    body: '<rect width="60" height="22.5" fill="#de3831"/><rect y="22.5" width="60" height="22.5" fill="#002395"/><rect y="15" width="60" height="15" fill="#fff"/><path d="M0 0 22 22.5 0 45Z" fill="#fff"/><rect y="18.5" width="60" height="8" fill="#007a4d"/><path d="M0 5 19 22.5 0 40Z" fill="#007a4d"/><path d="M0 8.5 17.5 22.5 0 36.5Z" fill="#ffb612"/><path d="M0 11.5 15 22.5 0 33.5Z" fill="#000"/>',
  },
}

export const flag_code = (code: string | null | undefined): string => {
  const raw = (code ?? '').trim().toUpperCase()
  return /^[A-Z]{2}$/.test(raw) ? raw : ''
}

export const flag_for = (code: string | null | undefined): FlagSpec | null => {
  const key = flag_code(code)
  return key ? FLAGS[key.toLowerCase()] ?? null : null
}

export const has_flag = (code: string | null | undefined): boolean => flag_for(code) !== null
