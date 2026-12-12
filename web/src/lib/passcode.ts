// This browser's passcode: a device id and secret from the server, kept only
// here. With the 6 digits they unwrap the vault key on the server; without
// this browser's secret the digits are useless. 5 wrong tries remove it.
import { api } from './api.ts';

type Device = { device_id: string; secret: string };
const key = (user: string) => `pw.passcode.${user}`;

export function device(user: string | undefined): Device | null {
	if (!user) return null;
	try {
		const d = JSON.parse(localStorage.getItem(key(user)) ?? 'null');
		return d && typeof d.device_id === 'string' && typeof d.secret === 'string' ? d : null;
	} catch {
		return null;
	}
}

export async function turnOn(user: string, password: string, passcode: string) {
	const d = await api<Device>('/auth/passcode', { body: { password, passcode } });
	localStorage.setItem(key(user), JSON.stringify({ device_id: d.device_id, secret: d.secret }));
}

export async function turnOff(user: string) {
	const d = device(user);
	if (d) await api('/auth/passcode/remove', { body: { device_id: d.device_id } }).catch(() => {});
	localStorage.removeItem(key(user));
}

/** true: unlocked. false: the passcode is gone (5 wrong tries); use the password. Throws on a wrong code. */
export async function unlockWith(user: string, passcode: string): Promise<boolean> {
	const d = device(user);
	if (!d) return false;
	const r = await api<{ unlocked: boolean; passcode_gone?: boolean }>('/auth/passcode/unlock', {
		body: { ...d, passcode },
		quiet: true
	});
	if (r.passcode_gone) localStorage.removeItem(key(user));
	return r.unlocked;
}
