<script lang="ts">
	import { resolve } from '$app/paths';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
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
	description={`${new Date(t.booked_on).toLocaleDateString(getLocale())} · ${data.account.name}${t.counterparty ? ` · ${t.counterparty}` : ''}`}
	crumbs={[{ label: m.bank_title(), href: back }]}
>
	{#if t.assigned}
		<p class="text-sm text-muted-foreground">{t.matched_label}</p>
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
