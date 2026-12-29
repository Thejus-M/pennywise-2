// "Photo info": only what is there, in one way of writing, and a map link that fits the device.
import { expect, test } from 'vitest';
import { mapLink, noCameraData, photoFacts, type PhotoInfo } from './photo-info.ts';

const none = { width: null, height: null, taken: null, zone: null, changed: null, camera: null, lens: null, software: null, exposure: null, aperture: null, iso: null, focal: null, flash: null, place: null };
const base: PhotoInfo = { mime: 'image/jpeg', bytes: 2_516_582, photo: none, name: null, way: null, added: '2026-12-22T20:15:00', said: null, said_weak: false, read: null };
const now = new Date('2026-12-29T12:00:00');
const lines = (i: Partial<PhotoInfo>, ua = '') => Object.fromEntries(photoFacts({ ...base, ...i }, now, ua).map((f) => [f.label, f.value]));

test('a photo of a phone says all it knows', () => {
	const photo = { ...none, width: 3000, height: 4000, taken: '2025-12-22 19:51:34', zone: '-11:15', camera: 'Acme X1', lens: 'Main', software: 'AcmeOS 3', exposure: '1/50', aperture: 1.8, iso: 125, focal: 26, flash: false, place: { lat: 15.5, lon: -73.01, altitude: 0, within: 5 } };
	expect(lines({ photo, name: 'IMG_1.jpg', read: { at: '2026-12-22T20:16:00', model: 'm:1', seconds: 44.6 } })).toEqual({
		Taken: '22-Dec-25 19:51 (-11:15)', Place: '15.50000, -73.01000 · within 5 m · 0 m high', Device: 'Acme X1', Lens: 'Main', Settings: 'f/1.8 · 1/50 s · ISO 125 · 26 mm', Software: 'AcmeOS 3',
		Size: '3000 × 4000 · 12.0 MP · 2.4 MB', Type: 'JPG', Name: 'IMG_1.jpg', 'Came from': 'Camera', Added: '22-Dec 20:15', Read: '22-Dec 20:16 by m:1 in 45 s'
	});
});
test('a fact with no value has no line', () => {
	expect(Object.keys(lines({}))).toEqual(['Size', 'Type', 'Added']);
	expect(Object.keys(lines({ photo: null }))).toEqual(['Size', 'Type', 'Added']);
	expect(noCameraData(base)).toBe(true);
	expect(noCameraData({ ...base, photo: { ...none, camera: 'X' } })).toBe(false);
});
test('where it came from, and the day that the name gives', () => {
	expect(lines({ name: 'Screenshot_20261214-201510.png', said: '2026-12-14 20:15:10' })).toMatchObject({ Taken: '14-Dec 20:15', 'Came from': 'Screenshot' });
	expect(lines({ name: 'IMG-20261214-WA0003.jpg', said: '2026-12-14 00:00:00' })).toMatchObject({ Taken: '14-Dec', 'Came from': 'WhatsApp' });
	expect(lines({ name: 'bill.pdf', way: 'pdf 2/3', said: '2026-12-14 09:05:00', said_weak: true })).toMatchObject({ 'Date of the file': '14-Dec 09:05', 'Came from': 'Page 2 of 3 of a PDF' });
	expect(lines({ way: 'offline' })['Came from']).toBe('Added with no connection');
});
test('the map app of the phone, or a map page', () => {
	expect(mapLink(15.5, -73.01, 'Mozilla/5.0 (Linux; Android 16)')).toBe('geo:15.5,-73.01?q=15.5,-73.01');
	expect(mapLink(15.5, -73.01, 'Mozilla/5.0 (iPhone; CPU iPhone OS 19_0)')).toBe('maps:?q=15.5,-73.01');
	expect(mapLink(15.5, -73.01, 'Mozilla/5.0 (X11; Linux x86_64)')).toMatch(/^https:\/\/www\.openstreetmap\.org\/\?mlat=15\.5&mlon=-73\.01/);
});
