<script lang="ts">
	import CopiesCard from '#lib/shell/CopiesCard.svelte';
	import Button from '#lib/ui/Button.svelte';
	import SettingRow from './SettingRow.svelte';
	import { store } from '#lib/store.svelte.ts';
</script>

<section class="card" id="copies"><CopiesCard /></section>
<section class="card">
	<SettingRow id="transfers" name="Find transfers" help="Money that moves between your own accounts is not spending. Every fetch looks for it. This looks at all your payments again.">
		<Button busy={store.findingTransfers} onclick={() => store.findTransfers()}>{store.findingTransfers ? 'Looking…' : 'Find transfers'}</Button>
	</SettingRow>
</section>
