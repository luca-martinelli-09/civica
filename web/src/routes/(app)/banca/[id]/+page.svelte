<script lang="ts">
	import { resolve } from '$app/paths';
	import PageSection from '#lib/components/app/page-section.svelte';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import AssignForm from './assign-form.svelte';
	import { api } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import type { PageProps } from './$types';

	/** «Assegna come…» su una pagina sua: la riga dell'estratto diventa il movimento che è davvero. */
	let { data }: PageProps = $props();

	const t = $derived(data.transaction);
	const back = $derived(`${resolve('/(app)/banca')}?conto=${data.account.id}`);
	let unmatching = $state(false);
</script>

<svelte:head><title>{m.bank_assign()} · {data.site.name}</title></svelte:head>

<FormLayout
	title={`${money(t.amount_cents)} · ${t.description}`}
	description={`${date(t.booked_on)} · ${data.account.name}${t.counterparty ? ` · ${t.counterparty}` : ''}`}
	crumbs={[{ label: m.bank_title(), href: back }]}
>
	{#if t.assigned}
		<PageSection title={m.bank_matched()}>
			<p class="text-sm">{t.matched_label}</p>
			<Button variant="outline" class="w-fit" onclick={() => (unmatching = true)}
				>{m.bank_unmatch()}</Button
			>
		</PageSection>
	{:else}
		{#key t.id}
			<AssignForm
				transaction={t}
				cancelHref={back}
				account={data.account}
				accounts={data.accounts}
				units={data.units}
				tags={data.tags}
				categories={data.categories}
			/>
		{/key}
	{/if}
</FormLayout>

<FormDialog
	bind:open={unmatching}
	destructive
	title={m.bank_unmatch_title()}
	description={m.bank_unmatch_hint()}
	submitLabel={m.bank_unmatch()}
	onsubmit={() => api(`/bank/transactions/${t.id}/match`, { method: 'DELETE' })}
/>
