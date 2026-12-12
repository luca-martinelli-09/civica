<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import { areaHint, areaLabel, LEVELS, type Level } from '#lib/oauth-areas.js';

	/**
	 * Un livello per area (Nessuno, Lettura, Scrittura): il consenso di un assistente MCP e le
	 * chiavi dell'API. Senza `canWrite` la scrittura resta spenta (il motivo lo dice la pagina).
	 */
	let {
		areas,
		levels = $bindable(),
		canWrite = true,
		hints = false
	}: {
		areas: string[];
		levels: Record<string, Level>;
		canWrite?: boolean;
		hints?: boolean;
	} = $props();
</script>

<ul class="flex flex-col divide-y rounded-md border text-sm">
	{#each areas as area (area)}
		<li class="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
			<span class="flex min-w-0 flex-col">
				<span>{areaLabel(area)}</span>
				{#if hints}<span class="text-xs text-muted-foreground">{areaHint(area)}</span>{/if}
			</span>
			<div role="group" aria-label={areaLabel(area)} class="flex rounded-md border p-0.5">
				{#each LEVELS as [level, label] (level)}
					<Button
						size="sm"
						variant={levels[area] === level ? 'secondary' : 'ghost'}
						aria-pressed={levels[area] === level}
						disabled={level === 'write' && !canWrite}
						onclick={() => (levels[area] = level)}
					>
						{label()}
					</Button>
				{/each}
			</div>
		</li>
	{/each}
</ul>
