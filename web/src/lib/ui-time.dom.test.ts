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
test('the same part adds up, and is sent once', () => {
	onPage('/trips/[id]');
	add('script', 60);
	add('script', 40.4);
	expect(take()).toEqual([{ page: '/trips/[id]', doing: 'open the page', what: 'script', ms: 100 }]);
	expect(take()).toEqual([]);
});
