<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import { dateTime } from '#lib/format.js';
	import { actionLabel } from './actions.js';

	/** Le azioni degli operatori su un oggetto, dalle più recenti: un feed, non una tabella. */
	let { actions }: { actions: Schemas['OperatorAction'][] } = $props();
</script>

<ol class="flex flex-col divide-y text-sm">
	{#each actions as a (a.id)}
		<li class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 py-2 first:pt-0">
			<span>
				<span class="font-medium">{actionLabel(a.action)}</span>
				<span class="text-muted-foreground">· {a.operator_name}</span>
			</span>
			<span class="text-xs whitespace-nowrap text-muted-foreground tabular-nums"
				>{dateTime(a.at)}</span
			>
		</li>
	{/each}
</ol>
