// Pure library and Workshop rules. Kept independent of the desktop bridge.
export function aspectMatches(tags: string[] | undefined, ratio: string) {
  if (!ratio) return true;
  return !!tags?.some((tag) => {
    const match = tag.match(/(\d+)\s*[x×]\s*(\d+)/i);
    if (!match || !Number(match[2])) return false;
    const r = Number(match[1]) / Number(match[2]);
    if (ratio === "portrait") return r < 1;
    if (ratio === "wide") return r >= 2;
    if (ratio === "16:9") return Math.abs(r - 16 / 9) < 0.02;
    return ratio === "16:10" && Math.abs(r - 1.6) < 0.02;
  });
}
export function automatic(item: {
  kind: string;
  app: number;
  author: string;
  id: string;
}) {
  return (
    item.kind !== "Web" ||
    (item.app === 0 &&
      item.author === "Drift" &&
      ["Chrome", "Grid", "Orbit", "Waves"].includes(item.id))
  );
}
export function reorder(ids: string[], index: number, step: number) {
  if (
    index < 0 ||
    index >= ids.length ||
    index + step < 0 ||
    index + step >= ids.length
  )
    return ids;
  const copy = ids.slice();
  const [id] = copy.splice(index, 1);
  if (step) copy.splice(index + step, 0, id);
  return copy;
}
export function timeLabel(min: number) {
  return [Math.floor(min / 60), min % 60]
    .map((v) => String(v).padStart(2, "0"))
    .join(":");
}
export function taskKey(id?: string, path?: string) {
  if (id) return id;
  return (path || "").split("/").join("\\").toLowerCase();
}
export function recent<T extends { id: string }>(
  ids: string[],
  items: T[],
): T[] {
  const byId = new Map(items.map((item) => [item.id, item]));
  return [...new Set(ids)].flatMap((id) => {
    const item = byId.get(id);
    return item ? [item] : [];
  });
}
