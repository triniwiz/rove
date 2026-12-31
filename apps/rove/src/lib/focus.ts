import { ref } from 'nativescript-vue';

export function useTiles() {
  const tiles = new Map<string, any>();

  function center(id: string) {
    const r = tiles.get(id)?.getBoundingClientRect();
    return r && { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  }

  return {
    keep(id: string, element: any) {
      if (element) {
        tiles.set(id, element.nativeView ?? element.$el?.nativeView);
      } else {
        tiles.delete(id);
      }
    },
    next(ids: string[], current: string, dx: number, dy: number): string | null {
      const sameRow = (a: { y: number }, b: { y: number }) => Math.abs(a.y - b.y) < 1;
      const at = ids.indexOf(current);
      const from = center(current);
      if (at < 0 || !from) {
        return null;
      }
      const step = dx || dy;
      let best = -1;
      let row = from;
      for (let i = at + step, to = center(ids[i]); to; i += step, to = center(ids[i])) {
        if (dx) {
          best = sameRow(from, to) ? i : -1;
          break;
        }
        if (sameRow(from, to)) {
          continue;
        }
        if (best < 0) {
          row = to;
        } else if (!sameRow(row, to) || Math.abs(to.x - from.x) >= Math.abs(center(ids[best])!.x - from.x)) {
          break;
        }
        best = i;
      }
      return best < 0 ? null : ids[best];
    },
    reveal: (id: string) => tiles.get(id)?.scrollIntoView({ block: 'center', behavior: 'smooth' }),
  };
}

export function useConfirm(run: () => void) {
  const asking = ref(false);
  return {
    asking,
    press() {
      if (asking.value) {
        run();
      }
      asking.value = !asking.value;
    },
  };
}
