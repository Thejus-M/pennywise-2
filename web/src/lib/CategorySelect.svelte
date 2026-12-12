<script lang="ts">
	import { ledger, type Category } from './ledger.svelte.ts';

	let {
		value = $bindable(''),
		direction = null,
		id = undefined,
		onchange = undefined,
		none = 'No category'
	}: {
		value?: string;
		direction?: 'in' | 'out' | null;
		id?: string;
		onchange?: (v: string) => void;
		none?: string;
	} = $props();

	const OUT = ['expense', 'transfer', 'lent', 'repaid', 'borrowed', 'loan_disbursal', 'adjustment', 'refund', 'reimbursement', 'income'];
	const IN = ['income', 'refund', 'reimbursement', 'transfer', 'borrowed', 'repaid', 'loan_disbursal', 'lent', 'adjustment', 'expense'];

	const groups = $derived.by(() => {
		const order = direction === 'in' ? IN : OUT;
		const live = ledger.categories.filter((c) => !c.archived);
		const tops = live.filter((c) => !c.parent_id);
		const rank = (c: Category) => {
			const i = order.indexOf(c.flow);
			return i < 0 ? 99 : i;
		};
		return tops
			.map((t, i) => ({ t, i }))
			.sort((a, b) => rank(a.t) - rank(b.t) || a.i - b.i)
			.map(({ t }) => ({ top: t, children: live.filter((c) => c.parent_id === t.id) }));
	});
</script>

<select {id} bind:value onchange={() => onchange?.(value)}>
	<option value="">{none}</option>
	{#each groups as g (g.top.id)}
		<optgroup label={g.top.name}>
			<option value={g.top.id}>{g.children.length ? `${g.top.name} (general)` : g.top.name}</option>
			{#each g.children as c (c.id)}
				<option value={c.id}>{c.name}</option>
			{/each}
		</optgroup>
	{/each}
</select>
