// Every category and subcategory has its own icon: a Lucide drawing (ISC licence),
// named in catIcons.json by the seed key ("food_out.delivery"). The drawings
// are in catIconNodes.json (rebuild: scripts/gen-cat-icons.py). A user's own
// category gets a spare icon no other category uses.
import NAMES from './catIcons.json';
import NODES from './catIconNodes.json';

export type IconNode = [string, Record<string, string>];

const MAP = NAMES as Record<string, string>;
const DRAW = NODES as unknown as Record<string, IconNode[]>;

/** Spare icons, in order, for categories that are not in the seed. */
export const SPARE: string[] = Object.entries(MAP)
	.filter(([k]) => k.startsWith('spare.'))
	.map(([, v]) => v);

export const seedIcons = (): Record<string, string> => MAP;
export const hasIcon = (name: string): boolean => !!DRAW[name];
export const iconNodes = (name: string): IconNode[] | undefined => DRAW[name];

/** The icon name for a category or subcategory: its own pick, else the seed's. '' when neither. */
export function catIconName(icon: string | null | undefined, key: string | null | undefined): string {
	const i = String(icon ?? '');
	if (i && DRAW[i]) return i;
	const k = String(key ?? '');
	return (k && !k.startsWith('spare.') && MAP[k]) || '';
}

/** An icon for a new category from its name ("Mutual funds" finds the seed's funds icon); '' when none fits. */
export function guessIcon(name: string): string {
	const words = name.toLowerCase().split(/[^a-z]+/).filter((w) => w.length > 2);
	for (const w of words) {
		if (DRAW[w]) return w;
		const k = Object.keys(MAP).find((key) => !key.startsWith('spare.') && key.split(/[._]/).some((p) => p === w || p === w.replace(/s$/, '')));
		if (k) return MAP[k];
	}
	return '';
}

/** Gives each icon-less category a spare icon that nothing else uses (stable: list order). */
export function spareIcons(used: Iterable<string>): () => string {
	const taken = new Set(used);
	let n = 0;
	return () => {
		for (let i = 0; i < SPARE.length; i++) {
			const s = SPARE[(n + i) % SPARE.length];
			if (!taken.has(s)) {
				taken.add(s);
				n = (n + i + 1) % SPARE.length;
				return s;
			}
		}
		return SPARE[n++ % SPARE.length]; // more categories than icons: repeat only now
	};
}
