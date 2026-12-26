// Short tips: while a fetch runs or a list loads, and one time when something new is on the screen.
import { load, save } from '#lib/local.ts';

export const HINT_DOTS = 'pw.hint.dots';
const now = $state<Record<string, boolean>>({});
export const wasSeen = (key: string) => !!now[key] || load(key) === '1';
export const seen = (key: string) => {
	now[key] = true;
	save(key, '1');
};

/** Each says one thing that the screens do not say by themselves. */
export const TIPS = [
	'A card bill has two dots: one for the bank payment, one for the card. Tap them to see more.',
	'A card bill paid in an app counts as a transfer. Write “HDFC card bill” in its note when the app does not see it.',
	'Paid for friends? Open the payment and tap Split. The part of each friend is not your spending.',
	'No photo at hand? A screenshot of the order works as a bill too.',
	'You can add a photo of a bill with no connection. It is sent when the server is back.',
	'A wrong category? Change it one time, and the next payments to that shop follow.',
	'Settings, Look has more than one way to change from dark to light.'
];

/** The tip of this moment: another one every `every` ms. */
export const tipAt = (now: number, every = 9000) => TIPS[Math.floor(now / every) % TIPS.length];
