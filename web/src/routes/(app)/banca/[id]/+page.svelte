<script lang="ts">
	import { resolve } from '$app/paths';
	import PageSection from '#lib/components/app/page-section.svelte';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import AssignForm from './assign-form.svelte';
	import type { PageProps } from './$types';

	/** «Assegna come…» su una pagina sua: la riga dell'estratto diventa il movimento che è davvero. */
	let { data }: PageProps = $props();

	const t = $derived(data.transaction);
	const back = $derived(`${resolve('/(app)/banca')}?conto=${data.account.id}`);
</script>

<svelte:head><title>{m.bank_assign()} · {m.app_name()}</title></svelte:head>

<FormLayout
	title={`${money(t.amount_cents)} · ${t.description}`}
	description={`${date(t.booked_on)} · ${data.account.name}${t.counterparty ? ` · ${t.counterparty}` : ''}`}
	crumbs={[{ label: m.bank_title(), href: back }]}
>
	{#if t.assigned}
		<PageSection title={m.bank_matched()}>
			<p class="text-sm">{t.matched_label}</p>
		</PageSection>
	{:else}
		{#key t.id}
			<AssignForm
				transaction={t}
				doneHref={back}
				account={data.account}
				accounts={data.accounts}
				units={data.units}
				tags={data.tags}
				categories={data.categories}
			/>
		{/key}
	{/if}
</FormLayout>
