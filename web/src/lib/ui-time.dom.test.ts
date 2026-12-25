// What the app tells about its speed holds no value of the user.
import { expect, test } from 'vitest';
import { add, nameOf, onPage, route, take } from './ui-time.ts';

test('an address keeps its route and loses its ids and its question', () => {
	expect(route('/api/v1/views/txns?q=Demo%20shop')).toBe('views/txns');
	expect(route('https://x.example/api/v1/bills/01a2ae32-ebde/live')).toBe('bills/:id/live');
	expect(route('/api/v1/people/Demo%20Friend/link')).toBe('people/:id/link');
});
test('a button is named by its kind and not by its words', () => {
	document.body.innerHTML = '<button class="svelte-1ab row" aria-label="Demo shop 500"><b>Demo shop</b></button>';
	expect(nameOf(document.querySelector('b'))).toBe('button.row');
});
test('things that run at the same time share the time, and it is sent once', () => {
	onPage('/trips/[id]');
	const t = performance.now();
	add('wait for views/a', t, t + 100);
	add('wait for views/b', t, t + 100);
	add('script', t + 80, t + 140, 1);
	expect(take()).toEqual([
		{ page: '/trips/[id]', doing: 'open the page', what: 'script', ms: 60 },
		{ page: '/trips/[id]', doing: 'open the page', what: 'wait for views/a', ms: 40 },
		{ page: '/trips/[id]', doing: 'open the page', what: 'wait for views/b', ms: 40 }
	]);
	expect(take()).toEqual([]);
});
test('what starts long after a tap is not blamed on the tap', () => {
	onPage('/bills');
	const t = performance.now();
	add('script', t + 9000, t + 9100, 1);
	expect(take()[0].doing).toBe('in the background');
});
