// Jeg's QuickJS omits RegExp. Keep recognition bounded and track UTF-8 bytes.
export const clamp = n => Math.max(0, Math.min(1, n));
const byte = n => Math.round(clamp(n) * 255).toString(16).padStart(2, "0");
export const hex = c => "#" + c.map(byte).join("");
const digits = "0123456789abcdef";
const ident = c => !!c && ("_-".includes(c) || c >= "0" && c <= "9" ||
  c >= "a" && c <= "z" || c >= "A" && c <= "Z" || c.charCodeAt(0) >= 128);

export function rgb(h, s, v, a = 1) {
  return [5, 3, 1].map(n => {
    const k = (n + h / 60) % 6;
    return v * (1 - s * Math.max(0, Math.min(k, 4 - k, 1)));
  }).concat(a);
}

export function hsv([r, g, b, a]) {
  const v = Math.max(r, g, b), d = v - Math.min(r, g, b);
  const h = !d ? 0 : v === r ? (g-b)/d : v === g ? 2+(b-r)/d : 4+(r-g)/d;
  return [(h*60+360)%360, v ? d/v : 0, v, a];
}

function number(token, scale = 1) {
  const percent = token.endsWith("%");
  if (percent) token = token.slice(0,-1);
  if (!token || token.endsWith(".") || [...token].some(c => !"+-.0123456789eE".includes(c))) return NaN;
  return Number(token) / (percent ? 100 : scale);
}

function parse(raw) {
  // Only ASCII CSS syntax can use JS string length as a UTF-8 byte count.
  for (let i = 0; i < raw.length; i++) if (raw.charCodeAt(i) > 127) return;
  let text = raw.toLowerCase();
  if (text[0] === "#") {
    let d = text.slice(1);
    if (![3,4,6,8].includes(d.length) || [...d].some(c => !digits.includes(c))) return;
    if (d.length < 5) d = [...d].map(c => c+c).join("");
    if (d.length === 6) d += "ff";
    return [0,2,4,6].map(i => parseInt(d.slice(i,i+2),16)/255);
  }
  const kind = text.slice(0,3);
  const body = text.slice(text.indexOf("(")+1,-1).trim();
  const comma = body.includes(",");
  const parts = comma ? body.split(",").map(x => x.trim()) :
    body.replaceAll("\n"," ").replaceAll("\t"," ").replaceAll("\r"," ").replaceAll("\f"," ")
      .replace("/", " / ").split(" ").filter(Boolean);
  if (!comma && parts.length !== 3 && (parts.length !== 5 || parts.splice(3,1)[0] !== "/")) return;
  if (parts.length !== 3 && parts.length !== 4) return;
  const alpha = parts.length === 4 ? clamp(number(parts.pop())) : 1;
  if (kind === "rgb") {
    if (comma && parts.some(x => x.endsWith("%") !== parts[0].endsWith("%"))) return;
    return parts.map(x => clamp(number(x,255))).concat(alpha);
  }
  let [angle, sat, light] = parts;
  if (angle.endsWith("%") || !sat.endsWith("%") || !light.endsWith("%")) return;
  let factor = 1;
  for (const [unit, scale] of [["turn",360],["grad",0.9],["rad",180/Math.PI],["deg",1]]) {
    if (angle.endsWith(unit)) {
      angle = angle.slice(0,-unit.length);
      factor = scale;
      break;
    }
  }
  const h = (number(angle)*factor%360+360)%360;
  const s = clamp(number(sat)), l = clamp(number(light)), v = l + s*Math.min(l,1-l);
  return rgb(h, v ? 2*(1-l/v) : 0, v, alpha);
}

export function scan(text, base = 0) {
  const matches = [];
  for (let i=0; i<text.length && matches.length<512;) {
    const cp = text.codePointAt(i);
    let end = i;
    if (!ident(text[i-1])) {
      if (text[i] === "#") {
        end = i+1;
        while (end < text.length && end-i <= 8 && digits.includes(text[end].toLowerCase())) end++;
      } else if ("rRhH".includes(text[i])) {
        const prefix = text.slice(i,i+5).toLowerCase();
        if (["rgb(","rgba(","hsl(","hsla("].some(p => prefix.startsWith(p))) {
          const close = text.slice(i,i+160).indexOf(")");
          if (close > 0) end = i+close+1;
        }
      }
    }
    if (end > i && !ident(text[end])) {
      const raw = text.slice(i,end);
      const color = parse(raw);
      if (color && color.every(Number.isFinite)) {
        matches.push({start:base,end:base+raw.length,raw,color});
        base += raw.length;
        i = end;
        continue;
      }
    }
    base += cp < 128 ? 1 : cp < 2048 ? 2 : cp < 65536 ? 3 : 4;
    i += cp > 65535 ? 2 : 1;
  }
  return matches;
}

export function format(raw, state) {
  const [h,s,v,a] = state, c = rgb(...state);
  if (raw[0] === "#") {
    let d = hex(c).slice(1, a < 1 || [5,9].includes(raw.length) ? 9 : 7);
    if (raw.length <= 5 && [0,2,4,6].every(i => d[i] === d[i+1]))
      d = [...d].filter((_,i) => !(i%2)).join("");
    return "#" + (raw === raw.toUpperCase() && raw !== raw.toLowerCase() ? d.toUpperCase() : d);
  }
  const l = v*(1-s/2), sat = l === 0 || l === 1 ? 0 : (v-l)/Math.min(l,1-l);
  const original = raw.slice(0,raw.indexOf("("));
  const comma = raw.includes(",");
  const tokens = raw.slice(original.length+1,-1).replaceAll(","," ").replaceAll("/"," ")
    .replaceAll("\n"," ").replaceAll("\t"," ").replaceAll("\r"," ").split(" ").filter(Boolean);
  const percent = n => +((n*100).toFixed(3))+"%";
  const hue = tokens[0].toLowerCase();
  const unit = ["turn","grad","rad","deg"].find(u => hue.endsWith(u)) || "";
  const angle = h * ({turn:1/360, grad:10/9, rad:Math.PI/180}[unit] || 1);
  const values = original.toLowerCase().startsWith("rgb")
    ? c.slice(0,3).map((x,i) => tokens[i]?.endsWith("%") ? percent(x) : Math.round(x*255))
    : [+angle.toFixed(5)+unit, percent(sat), percent(l)];
  const alpha = a < 1 || tokens.length === 4;
  const name = original + (comma && alpha && original.length === 3
    ? (original === original.toUpperCase() ? "A" : "a") : "");
  const opacity = tokens[3]?.endsWith("%") ? percent(a) : +a.toFixed(4);
  return name + "(" + values.join(comma ? ", " : " ") +
    (alpha ? (comma ? ", " : " / ") + opacity : "") + ")";
}
