// "Photo info": what a bill photo says about itself, and how it came here, as lines. No value: no line.
import { day, moment } from '#lib/format.ts';

export type PhotoInfo = {
	mime: string;
	bytes: number;
	photo: {
		width: number | null; height: number | null; taken: string | null; zone: string | null; changed: string | null;
		camera: string | null; lens: string | null; software: string | null;
		exposure: string | null; aperture: number | null; iso: number | null; focal: number | null; flash: boolean | null;
		place: { lat: number; lon: number; altitude: number | null; within: number | null } | null;
	} | null;
	name: string | null;
	way: string | null;
	added: string;
	/** The day that the file's name (or `said_weak`: only the file) gives, for a photo with no camera time. */
	said: string | null;
	said_weak: boolean;
	read: { at: string; model: string; seconds: number } | null;
};
export type Fact = { label: string; value: string; /** Opens a map, only when the user taps it. */ map?: string };

const size = (n: number) => (n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB');
/** "+05:30" of a moment on this device. */
function zoneHere(at: string): string {
	const m = -new Date(at).getTimezoneOffset();
	const two = (n: number) => String(Math.floor(n)).padStart(2, '0');
	return `${m < 0 ? '-' : '+'}${two(Math.abs(m) / 60)}:${two(Math.abs(m) % 60)}`;
}
/** The clock of the camera, as it wrote it. A day alone has no clock. */
function when(t: string, now: Date): string {
	const at = t.replace(' ', 'T');
	return at.endsWith('T00:00:00') ? day(at.slice(0, 10), now) : moment(at, now);
}
/** The map app of a phone; on a computer a map page. */
export function mapLink(lat: number, lon: number, ua: string, touchMac = false): string {
	const at = `${lat},${lon}`;
	if (/Android/.test(ua)) return `geo:${at}?q=${at}`;
	if (/iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && touchMac)) return `maps:?q=${at}`;
	return `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=17/${lat}/${lon}`;
}
/** Where the picture was made, by its name and what the app said. */
function from(i: PhotoInfo): string {
	const n = i.name ?? '';
	const pdf = /^pdf (\d+)\/(\d+)$/.exec(i.way ?? '');
	const kind = /screenshot|screen[ _-]?shot/i.test(n) ? 'Screenshot' : /whatsapp|^(img|vid)-\d{8}-wa\d+/i.test(n) ? 'WhatsApp' : pdf ? (pdf[2] === '1' ? 'PDF' : `Page ${pdf[1]} of ${pdf[2]} of a PDF`) : i.photo?.taken && i.photo.camera ? 'Camera' : '';
	const way = i.way === 'offline' ? 'added with no connection' : i.way === 'import' ? 'brought by an import' : '';
	const all = [kind, way].filter(Boolean).join(', ');
	return all.charAt(0).toUpperCase() + all.slice(1);
}

export function photoFacts(i: PhotoInfo, now = new Date(), ua = '', touchMac = false): Fact[] {
	const p = i.photo;
	const out: Fact[] = [];
	const add = (label: string, value: string | null | undefined | false, map?: string) => { if (value) out.push(map ? { label, value, map } : { label, value }); };
	if (p?.taken) add('Taken', when(p.taken, now) + (p.zone && p.zone !== zoneHere(p.taken.replace(' ', 'T')) ? ` (${p.zone})` : ''));
	else if (i.said) add(i.said_weak ? 'Date of the file' : 'Taken', when(i.said, now));
	add('Changed', p?.changed && when(p.changed, now));
	if (p?.place) {
		const { lat, lon, altitude, within } = p.place;
		add('Place', [`${lat.toFixed(5)}, ${lon.toFixed(5)}`, within && `within ${within} m`, altitude != null && `${altitude} m high`].filter(Boolean).join(' · '), mapLink(lat, lon, ua, touchMac));
	}
	add('Device', p?.camera);
	add('Lens', p?.lens);
	add('Settings', p && [p.aperture && `f/${p.aperture}`, p.exposure && `${p.exposure} s`, p.iso && `ISO ${p.iso}`, p.focal && `${p.focal} mm`, p.flash && 'flash'].filter(Boolean).join(' · '));
	add('Software', p?.software);
	const dots = p?.width && p.height ? p.width * p.height : 0;
	add('Size', [dots && `${p!.width} × ${p!.height}`, dots >= 1e6 && `${(dots / 1e6).toFixed(1)} MP`, size(i.bytes)].filter(Boolean).join(' · '));
	add('Type', i.mime.replace('image/', '').replace('jpeg', 'jpg').toUpperCase());
	add('Name', i.name);
	add('Came from', from(i));
	add('Added', moment(i.added, now));
	add('Read', i.read && `${moment(i.read.at, now)} by ${i.read.model} in ${Math.max(1, Math.round(i.read.seconds))} s`);
	return out;
}
/** The camera wrote nothing in it (a screenshot, or a photo sent by a chat app). */
export const noCameraData = (i: PhotoInfo) => !!i.photo && !i.photo.taken && !i.photo.camera && !i.photo.place;
