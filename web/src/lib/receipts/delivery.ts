// Online orders on their way: what a line about one says, and what an answer
// does on the screen until the server's own list is back. Which payments are
// orders and when they are due is worked out by the server (core::delivery).

/* eslint-disable @typescript-eslint/no-explicit-any */
type Any = any;

export type Delivery = {
	txnId: string | null;
	billId: string | null;
	state: 'waiting' | 'received' | 'not_online';
	dueOn: string;
	/** The day is here: ask "Received it?". */
	ask: boolean;
	byUser: boolean;
	name: string;
	boughtOn: string;
	amount: number | null;
};
export type Answer = 'received' | 'not_yet' | 'not_online' | 'wait' | 'date' | 'auto';
/** What is waited for: a payment, or a bill that has none yet. */
export type Target = { txnId?: string | null; billId?: string | null };

const same = (d: Delivery, t: Target) => (t.txnId ? d.txnId === t.txnId : !!t.billId && d.billId === t.billId);

export const deliveryOf = (list: Delivery[], t: Target): Delivery | null => list.find((d) => same(d, t)) ?? null;
/** The server stores an answer on the payment when there is one. */
export const targetOf = (d: Delivery): Target => (d.txnId ? { txnId: d.txnId } : { billId: d.billId });

/** The list after an answer. Waiting anew has no date yet on this side: the server's list brings it. */
export function answered(list: Delivery[], t: Target, answer: Answer, dueOn = ''): Delivery[] {
	return list.map((d) => {
		if (!same(d, t)) return d;
		if (answer === 'date') return { ...d, state: 'waiting', dueOn, ask: false, byUser: true };
		if (answer === 'not_yet') return { ...d, state: 'waiting', ask: false, byUser: true };
		if (answer === 'received' || answer === 'not_online') return { ...d, state: answer, ask: false, byUser: true };
		return d;
	});
}

/** The answer in the past tense, for the toast. */
export const answerText: Record<Answer, string> = {
	received: 'Marked as received.',
	not_yet: 'Will ask again in 2 days.',
	not_online: 'Not waiting for this one.',
	wait: 'Waiting for the delivery.',
	date: 'Delivery date changed.',
	auto: 'Back to the guess.'
};
