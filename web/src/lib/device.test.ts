import 'fake-indexeddb/auto';
import { beforeEach, expect, test } from 'vitest';
import * as d from './device.ts';

const dump = () =>
	new Promise<string>((ok) => {
		const r = indexedDB.open('pennywise-device', 1);
		r.onsuccess = () => {
			const t = r.result.transaction(['users', 'boxes', 'meta', 'now']);
			const parts: string[] = [];
			for (const s of ['users', 'boxes', 'meta', 'now']) {
				t.objectStore(s).getAll().onsuccess = (e) => {
					for (const v of (e.target as IDBRequest).result) {
						const walk = (x: unknown): string =>
							x instanceof ArrayBuffer || ArrayBuffer.isView(x) ? Buffer.from(x as ArrayBuffer).toString('latin1') : x && typeof x === 'object' && !(x instanceof CryptoKey) ? Object.values(x).map(walk).join('|') : String(x);
						parts.push(walk(v));
					}
				};
			}
			t.oncomplete = () => (r.result.close(), ok(parts.join('\n')));
		};
	});

beforeEach(async () => {
	await d.openDevice(); // makes the stores
	await d.lock();
	const r = indexedDB.open('pennywise-device', 1);
	await new Promise<void>((ok) => {
		r.onsuccess = () => {
			const t = r.result.transaction(['users', 'boxes', 'meta', 'now'], 'readwrite');
			for (const s of ['users', 'boxes', 'meta', 'now']) t.objectStore(s).clear();
			t.oncomplete = () => (r.result.close(), ok());
		};
	});
});

test('a log out keeps the data closed, and the password opens it with no server', async () => {
	await d.enter('asha', 'a long password');
	await d.setSaved('snap', 'CHAIR 900');
	expect(await dump()).not.toContain('CHAIR');
	await d.lock();
	expect(await d.openDevice()).toBeNull();
	expect(await d.getSaved('snap')).toBeNull();
	expect(await d.enterOffline('asha', 'not the password')).toBe('wrong');
	expect(await d.getSaved('snap')).toBeNull();
	expect(await d.enterOffline(' Asha', 'a long password')).toBe('open');
	expect(await d.getSaved('snap')).toBe('CHAIR 900');
});
test('while logged in, a new page opens the data at once', async () => {
	await d.enter('asha', 'a long password');
	await d.setSaved('snap', 'x');
	expect(await d.openDevice()).toBe('asha');
	expect(await d.getSaved('snap')).toBe('x');
});
test('another user sees nothing, and both keep their own data', async () => {
	await d.enter('asha', 'a long password');
	await d.setSaved('snap', 'of asha');
	await d.setPhoto('/p/1', new Uint8Array([1, 2]).buffer, 'image/png');
	await d.lock();
	await d.enter('ravi', 'another password');
	expect(await d.getSaved('snap')).toBeNull();
	expect(await d.photos()).toEqual([]);
	expect(await d.getPhoto('/p/1')).toBeNull();
	await d.setSaved('snap', 'of ravi');
	await d.lock();
	await d.enter('asha', 'a long password');
	expect(await d.getSaved('snap')).toBe('of asha');
	expect((await d.getPhoto('/p/1'))?.type).toBe('image/png');
});
test('a password changed here keeps the data; one changed elsewhere drops it', async () => {
	await d.enter('asha', 'a long password');
	await d.setSaved('snap', 'x');
	await d.changePassword('asha', 'a long password', 'the second password');
	expect(await d.getSaved('snap')).toBe('x');
	await d.lock();
	expect(await d.enterOffline('asha', 'a long password')).toBe('wrong');
	expect(await d.enterOffline('asha', 'the second password')).toBe('open');
	expect(await d.getSaved('snap')).toBe('x');
	await d.lock();
	await d.enter('asha', 'the third password');
	expect(await d.getSaved('snap')).toBeNull();
});
test('a session with no password here: a log out removes what nothing could open', async () => {
	await d.claim('demo');
	await d.setSaved('snap', 'x');
	expect(await d.openDevice()).toBe('demo');
	await d.lock();
	await d.claim('demo');
	expect(await d.getSaved('snap')).toBeNull();
});
test('a session does not open data that only the password opens', async () => {
	await d.enter('asha', 'a long password');
	await d.setSaved('snap', 'x');
	await d.lock();
	await d.claim('asha');
	expect(d.ready()).toBe(false);
	expect(await d.enterOffline('asha', 'a long password')).toBe('open');
	expect(await d.getSaved('snap')).toBe('x');
});
test('photos stay below the limit, the oldest go first', async () => {
	await d.enter('asha', 'a long password');
	for (const n of [1, 2, 3]) {
		await d.setPhoto(`/p/${n}`, new ArrayBuffer(40), 'image/jpeg', 100);
		await new Promise((r) => setTimeout(r, 3));
	}
	expect((await d.photos()).map((p) => p.path).sort()).toEqual(['/p/2', '/p/3']);
});

test('a photo added with no server waits encrypted, also after a log out, until it is taken off', async () => {
	await d.enter('asha', 'a long password');
	const file = new File(['JPEGDATA of a bill'], 'IMG_20261224_131100.jpg', { type: 'image/jpeg', lastModified: 1_766_000_000_000 });
	expect(await d.keepOut(file, 'txn-1')).toBe(true);
	expect(await d.keepOut(new File(['second'], 'b.jpg', { type: 'image/jpeg' }))).toBe(true);
	const [first] = await d.outIds();
	expect(await dump()).not.toMatch(/JPEGDATA|IMG_2026/);
	await d.lock();
	expect(await d.outIds()).toEqual([]);
	expect(await d.keepOut(file)).toBe(false);
	await d.enter('asha', 'a long password');
	expect(await d.outIds()).toHaveLength(2);
	const p = (await d.outOf(first))!;
	expect([await p.file.text(), p.file.name, p.file.type, p.file.lastModified, p.about.linkTo]).toEqual(['JPEGDATA of a bill', file.name, 'image/jpeg', file.lastModified, 'txn-1']);
	// Another user of this device sees none of them.
	await d.enter('ravi', 'another password');
	expect(await d.outIds()).toEqual([]);
	await d.enter('asha', 'a long password');
	await d.dropOut(first);
	expect(await d.outIds()).toHaveLength(1);
});

test('the finger opens the saved data with no server, and only with its own secret', async () => {
	await d.enter('asha', 'a long password');
	await d.addFinger('asha', 'a long password', 'the secret of the finger');
	await d.setSaved('snap', 'CHAIR 900');
	await d.lock();
	expect(await d.enterFinger('asha', 'another secret')).toBe(false);
	expect(await d.getSaved('snap')).toBeNull();
	expect(await d.enterFinger('ravi', 'the secret of the finger')).toBe(false);
	expect(await d.enterFinger('asha', 'the secret of the finger')).toBe(true);
	expect(await d.getSaved('snap')).toBe('CHAIR 900');
});

test('a password changed on another device: the photos that wait open with the one from before', async () => {
	const pic = (t: string) => new File([t], t + '.jpg', { type: 'image/jpeg' });
	await d.enter('asha', 'a long password');
	await d.setSaved('snap', 'x');
	await d.keepOut(pic('one'));
	const [id] = await d.outIds();
	await d.setFirst(id, '["Tea 10.00"]');
	await d.lock();
	await d.enter('asha', 'the new password');
	expect(await d.getSaved('snap')).toBeNull();
	expect([await d.outIds(), (await d.oldIds()).length]).toEqual([[], 1]);
	await d.keepOut(pic('two'));
	// It stays over a log out, and over a second change.
	await d.lock();
	await d.enter('asha', 'the third password');
	expect((await d.oldIds()).length).toBe(2);
	expect(await d.openOld('no such password')).toBe(false);
	expect(await d.openOld('a long password')).toBe(true);
	expect((await d.outOf(id))?.file.name).toBe('one.jpg');
	expect(await d.openOld('the new password')).toBe(true);
	expect([(await d.outIds()).length, await d.oldIds()]).toEqual([2, []]);
});
test('a photo that waits keeps its link, and nothing of it stays after it went', async () => {
	await d.enter('asha', 'a long password');
	await d.keepOut(new File(['p'], 'p.jpg', { type: 'image/jpeg' }));
	const [id] = await d.outIds();
	expect(await d.linkOut(id, 'txn-1')).toBe(true);
	expect((await d.outOf(id))?.about.linkTo).toBe('txn-1');
	await d.dropOut(id);
	expect(await d.linkOut(id, 'txn-2')).toBe(false);
	await d.setFirst(id, '["late"]');
	expect([await d.outIds(), await d.getFirst(id)]).toEqual([[], null]);
});
