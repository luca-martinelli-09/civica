<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';

	/**
	 * Dodici mesi a barre, una serie sola: il valore del mese si legge sopra il grafico passando
	 * col mouse o con la tastiera; la tabella nascosta li dà tutti ai lettori di schermo.
	 */
	let {
		months,
		label,
		show
	}: {
		months: Schemas['MonthValue'][];
		label: string;
		/** Come si scrive un valore (importi, conteggi). */
		show: (value: number) => string;
	} = $props();

	const top = $derived(Math.max(1, ...months.map((x) => x.value)));
	let over = $state<number | null>(null);
	const at = $derived(months[over ?? months.length - 1]);
	const name = (iso: string, month: 'narrow' | 'long') =>
		new Intl.DateTimeFormat(getLocale(), {
			month,
			...(month === 'long' && { year: 'numeric' })
		}).format(new Date(`${iso}T00:00`));
</script>

<div class="flex flex-col gap-2">
	<p class="flex justify-between text-xs text-muted-foreground" aria-hidden="true">
		<span>{at ? name(at.month, 'long') : ''}</span>
		<span class="font-medium text-foreground tabular-nums">{at ? show(at.value) : ''}</span>
	</p>
	<div
		class="flex h-24 items-stretch border-b"
		aria-hidden="true"
		onpointerleave={() => (over = null)}
	>
		{#each months as x, i (x.month)}
			<!-- tutta la colonna risponde al mouse, non solo la barra -->
			<div
				class="flex flex-1 items-end px-px"
				role="presentation"
				onpointerenter={() => (over = i)}
			>
				<div
					class={[
						'mx-auto w-full max-w-6 rounded-t bg-primary transition-opacity',
						over !== null && over !== i && 'opacity-40'
					]}
					style:height={x.value > 0 ? `max(2px, ${(x.value / top) * 100}%)` : '0'}
				></div>
			</div>
		{/each}
	</div>
	<div class="flex text-center text-[0.6875rem] text-muted-foreground" aria-hidden="true">
		{#each months as x (x.month)}<span class="flex-1">{name(x.month, 'narrow')}</span>{/each}
	</div>
	<table class="sr-only">
		<caption>{label}</caption>
		<thead><tr><th scope="col">{m.home_month()}</th><th scope="col">{label}</th></tr></thead>
		<tbody>
			{#each months as x (x.month)}
				<tr><th scope="row">{name(x.month, 'long')}</th><td>{show(x.value)}</td></tr>
			{/each}
		</tbody>
	</table>
</div>
