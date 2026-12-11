<script lang="ts">
	import { resolve } from '$app/paths';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	let { structure }: { structure: Schemas['Structure'] } = $props();

	const formName = (code: string) =>
		structure.legal_forms.find((f) => f.code === code)?.name ?? code;
	const registries = [
		['sport_registry', m.registry_sport],
		['runts', m.registry_runts],
		['regional_music_schools', m.registry_music_schools],
		['pa_recognition', m.registry_pa]
	] as const;
	const registryName = (code: string) => registries.find(([c]) => c === code)?.[1]() ?? code;
	// la modifica è sulla pagina entita/[id]
	const href = (id: string) => resolve('/(app)/impostazioni/organizzazione/entita/[id]', { id });

	// Stripe: si apre l'onboarding di Stripe, che poi riporta qui
	let stripeError = $state<string | null>(null);
	async function connectStripe(entity: string) {
		stripeError = null;
		try {
			const link = await api<Schemas['StripeLink']>(`/legal-entities/${entity}/stripe-onboarding`, {
				method: 'POST'
			});
			window.location.assign(link.url);
		} catch (e) {
			stripeError =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}

	type E = Schemas['Structure']['legal_entities'][number];
	const columns: Column<E>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.org_legal_form(), cell: formCell },
		{
			label: m.org_col_registrations(),
			cell: registrationsCell,
			from: 'lg',
			has: (e) => e.registrations.length > 0
		},
		{ label: m.people_tax_code(), cell: taxCell, from: 'xl' },
		{ label: m.org_col_stripe(), cell: stripeCell, from: 'lg', noMobile: true }
	];
</script>

{#snippet nameCell(e: E)}
	<span class="flex flex-wrap items-center gap-1">
		<span class="font-medium">{e.name}</span>
		{#if e.ets_branch}<Badge variant="outline">{m.org_ets_branch()}</Badge>{/if}
	</span>
{/snippet}
{#snippet formCell(e: E)}{formName(e.legal_form)}{/snippet}
{#snippet registrationsCell(e: E)}
	<span class="flex flex-wrap gap-1">
		{#each e.registrations as r (r.registry + r.number)}
			<Badge variant="outline">{registryName(r.registry)} {r.number}</Badge>
		{/each}
	</span>
{/snippet}
{#snippet taxCell(e: E)}<span class="font-mono">{e.tax_code}</span>{/snippet}
{#snippet stripeCell(e: E)}
	{#if e.stripe_charges_enabled}<Badge variant="outline">{m.org_stripe_ready()}</Badge>{:else}—{/if}
{/snippet}
{#snippet menu(e: E)}
	<RowMenu
		name={e.name}
		actions={[
			{ label: m.edit(), href: href(e.id) },
			...(e.stripe_charges_enabled
				? []
				: [
						{
							label:
								e.stripe_charges_enabled === false ? m.org_stripe_resume() : m.org_stripe_connect(),
							onselect: () => connectStripe(e.id)
						}
					])
		]}
	/>
{/snippet}

<PageSection title={m.org_entities()}>
	{#snippet description()}{m.org_entities_description()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" href={href('nuovo')}>
			<PlusIcon data-icon="inline-start" />
			{m.org_entity_new()}
		</Button>
	{/snippet}
	{#if structure.legal_entities.length === 0}
		<p class="text-sm text-muted-foreground">{m.org_entities_empty()}</p>
	{:else}
		<DataTable
			rows={structure.legal_entities}
			key={(e) => e.id}
			name={(e) => e.name}
			label={m.org_entities()}
			{columns}
			{menu}
		/>
	{/if}
	{#if stripeError}<ErrorAlert message={stripeError} />{/if}
</PageSection>
