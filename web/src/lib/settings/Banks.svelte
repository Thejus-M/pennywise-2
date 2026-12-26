<script lang="ts">
	import BanksCard from '#lib/shell/BanksCard.svelte';
	import LinkRow from './LinkRow.svelte';
	import TuneRows from './TuneRows.svelte';
</script>

<BanksCard />
<div class="card links"><LinkRow id="records" href="/settings/records" icon="clock" name="Fetch records" help="What the last 10 fetches of each bank did, with pictures" /></div>
<TuneRows page="banks" />

<style>.links { padding: 4px; }</style>
