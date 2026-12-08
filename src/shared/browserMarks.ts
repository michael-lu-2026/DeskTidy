/** 常用浏览器品牌图标（SVG data URL），未安装时也能显示，仅灰显禁用 */

function svg(body: string) {
  return `data:image/svg+xml;utf8,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48">${body}</svg>`,
  )}`;
}

export const BROWSER_MARKS: Record<string, string> = {
  system: svg(
    `<circle cx="24" cy="24" r="18" fill="#5B8DEF"/>
     <ellipse cx="24" cy="24" rx="8" ry="18" fill="none" stroke="#fff" stroke-width="2.2"/>
     <path d="M7 24h34M24 6c6 6 9 12 9 18s-3 12-9 18c-6-6-9-12-9-18s3-12 9-18z" fill="none" stroke="#fff" stroke-width="2"/>
     <path d="M9.5 16h29M9.5 32h29" fill="none" stroke="#fff" stroke-width="1.6" opacity=".85"/>`,
  ),
  chrome: svg(
    `<circle cx="24" cy="24" r="20" fill="#fff"/>
     <circle cx="24" cy="24" r="8.5" fill="#1A73E8"/>
     <circle cx="24" cy="24" r="5.2" fill="#fff"/>
     <path d="M24 4a20 20 0 0 1 17.3 10H24z" fill="#EA4335"/>
     <path d="M41.3 14A20 20 0 0 1 30 42.5L24 24z" fill="#FBBC04"/>
     <path d="M30 42.5A20 20 0 0 1 6.7 14H24z" fill="#34A853"/>
     <circle cx="24" cy="24" r="8.5" fill="none" stroke="#fff" stroke-width="3.2"/>`,
  ),
  edge: svg(
    `<defs>
       <linearGradient id="e" x1="8" y1="6" x2="40" y2="42" gradientUnits="userSpaceOnUse">
         <stop stop-color="#0C59A4"/><stop offset="1" stop-color="#36C4F3"/>
       </linearGradient>
     </defs>
     <circle cx="24" cy="24" r="20" fill="url(#e)"/>
     <path d="M10 28c3-10 12-16 22-15 2 8-2 16-10 19-2 1-4 1-6 0 5 1 10-1 13-5 2-3 3-7 1-11-5 4-12 5-18 2 2 5 6 9 12 10-7 1-14-3-14-10z" fill="#fff"/>`,
  ),
  firefox: svg(
    `<defs>
       <linearGradient id="f" x1="8" y1="8" x2="40" y2="40" gradientUnits="userSpaceOnUse">
         <stop stop-color="#FF9100"/><stop offset="1" stop-color="#FF3A00"/>
       </linearGradient>
     </defs>
     <circle cx="24" cy="24" r="20" fill="url(#f)"/>
     <path d="M34 19c-1-5-5-9-10-10 6 3 8 8 7 13-4-5-10-7-16-5 3 7 10 11 18 10-1 3-4 5-8 6 9-1 15-8 15-16 0-1 0-2-.2-3z" fill="#FFD08A"/>
     <circle cx="27" cy="23" r="7" fill="#0060DF"/>
     <circle cx="27" cy="23" r="3.2" fill="#fff"/>`,
  ),
  brave: svg(
    `<path d="M24 4l14 6v10c0 11-6 18-14 22-8-4-14-11-14-22V10z" fill="#FB542B"/>
     <path d="M16 14h16l-2 6h-4l2 10h-8l2-10h-4z" fill="#fff"/>
     <path d="M18 14l-4 4 2 2 4-4zm12 0l4 4-2 2-4-4z" fill="#FFC7B3"/>`,
  ),
  opera: svg(
    `<circle cx="24" cy="24" r="20" fill="#FF1B2D"/>
     <ellipse cx="24" cy="24" rx="8" ry="14" fill="none" stroke="#fff" stroke-width="4"/>
     <ellipse cx="24" cy="24" rx="4.5" ry="11" fill="#FF1B2D"/>`,
  ),
  qq: svg(
    `<circle cx="24" cy="24" r="20" fill="#12B7F5"/>
     <ellipse cx="24" cy="26" rx="11" ry="10" fill="#fff"/>
     <circle cx="19.5" cy="24" r="2.2" fill="#111"/>
     <circle cx="28.5" cy="24" r="2.2" fill="#111"/>
     <path d="M18 31c2.5 2 9.5 2 12 0" fill="none" stroke="#111" stroke-width="1.8" stroke-linecap="round"/>
     <path d="M14 18c2-5 6-8 10-8s8 3 10 8" fill="#fff"/>
     <circle cx="15" cy="30" r="3" fill="#fff"/><circle cx="33" cy="30" r="3" fill="#fff"/>`,
  ),
  "360se": svg(
    `<circle cx="24" cy="24" r="20" fill="#00B240"/>
     <circle cx="24" cy="24" r="12" fill="#fff"/>
     <path d="M24 14a10 10 0 1 1-8.7 5" fill="none" stroke="#00B240" stroke-width="4" stroke-linecap="round"/>
     <circle cx="24" cy="24" r="4.5" fill="#00B240"/>`,
  ),
  "360chrome": svg(
    `<circle cx="24" cy="24" r="20" fill="#00A0E9"/>
     <circle cx="24" cy="24" r="12" fill="#fff"/>
     <path d="M24 14a10 10 0 1 1-8.7 5" fill="none" stroke="#00A0E9" stroke-width="4" stroke-linecap="round"/>
     <circle cx="24" cy="24" r="4.5" fill="#00A0E9"/>`,
  ),
};

export function browserMark(id: string) {
  return BROWSER_MARKS[id] || BROWSER_MARKS.system;
}
