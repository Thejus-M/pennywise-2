import 'fake-indexeddb/auto';
import { expect, test } from 'vitest';
import * as d from './device.ts';
test('held split survives a password changed elsewhere, as its photo does', async () => {
	await d.openDevice();
	await d.enter('asha', 'first password');
	expect(await d.keepOut(new File([new Uint8Array([1, 2, 3])], 'a.jpg', { type: 'image/jpeg' }))).toBeTruthy();
	const id = (await d.outIds())[0];
	expect(await d.setSplit(id, '{"x":1}')).toBe(true);
	await d.lock();
	await d.enter('asha', 'second password');
	const old = (await d.oldIds()).length;
	const moved = await (d as any).openOld('first password').catch((e: any) => String(e));
	expect([old, moved, (await d.outIds()).length, await d.getSplit(id)]).toEqual([1, true, 1, '{"x":1}']);
});
