// Quoted fields may contain delimiters, doubled quotes and line breaks.
export function rows(input, separator) {
  const text = input.startsWith("\uFEFF") ? input.slice(1) : input;
  const result = [];
  let row = [], cell = "", quoted = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quoted) {
      if (ch !== '"') cell += ch;
      else if (text[i + 1] === '"') { cell += '"'; i++; }
      else quoted = false;
    } else if (ch === '"' && !cell) {
      quoted = true;
    } else if (ch === separator) {
      row.push(cell);
      cell = "";
    } else if (ch === "\r" || ch === "\n") {
      if (ch === "\r" && text[i + 1] === "\n") i++;
      result.push([...row, cell]);
      row = [];
      cell = "";
    } else cell += ch;
  }
  if (quoted) throw new Error("Unclosed quoted field");
  if (row.length || cell || text.endsWith('"')) result.push([...row, cell]);
  return result;
}
