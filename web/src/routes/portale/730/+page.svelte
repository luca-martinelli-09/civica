<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const now = new Date().getFullYear();

	function pick(year: string) {
		const url = resolve('/portale/730');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?anno=${year}`);
	}
</script>

<svelte:head><title>{m.tax_summary_title()}</title></svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl font-[650] tracking-[-0.02em]">{m.tax_summary_title()}</h1>
	<p class="text-muted-foreground">{m.portal_tax_description()}</p>
</header>

<Field.Field class="w-32">
	<Field.FieldLabel for="portal-year">{m.tax_summary_year()}</Field.FieldLabel>
	<Choice
		id="portal-year"
		items={[now, now - 1, now - 2].map((y) => ({ value: String(y), label: String(y) }))}
		value={String(data.year)}
		onchange={(v) => pick(v)}
	/>
</Field.Field>

<Card.Root>
	<Card.Content>
		{#if data.rows.length === 0}
			<p class="text-sm text-muted-foreground">{m.tax_summary_empty()}</p>
		{:else}
			<ul class="flex flex-col gap-4">
				{#each data.rows as r (`${r.rule}-${r.receipts.join()}`)}
					<li class="flex flex-col gap-0.5">
						<span class="flex justify-between gap-2">
							<span class="font-medium">{r.beneficiary}</span>
							<span class="tabular-nums">{money(r.deductible_cents)}</span>
						</span>
						<span class="text-sm text-muted-foreground">{r.rule_name} · {r.legal_ref}</span>
						<span class="text-sm text-muted-foreground">
							{m.tax_summary_receipts({ list: r.receipts.join(', ') })}
						</span>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>
