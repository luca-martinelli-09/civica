<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { date } from '#lib/format.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ArrowUpDownIcon from '@lucide/svelte/icons/arrow-up-down';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const reason: Record<string, () => string> = {
		email: m.dup_reason_email,
		phone: m.dup_reason_phone,
		name_birth: m.dup_reason_name_birth,
		name: m.dup_reason_name,
		tax_code: m.dup_reason_tax_code,
		vat_number: m.dup_reason_vat_number
	};
	const details = (p: Schemas['PersonRow']) =>
		[p.birth_date && date(p.birth_date), p.tax_code, p.email, p.phone, p.city]
			.filter(Boolean)
			.join(' · ') || '—';

	type Org = Schemas['Organization'];
	const orgDetails = (o: Org) =>
		[o.tax_code, o.vat_number, o.email, o.address].filter(Boolean).join(' · ') || '—';

	// l'unione delle organizzazioni: quale resta si sceglie nella conferma
	let merging = $state<{ kept: Org; merged: Org } | null>(null);
	let mergeOpen = $state(false);
	function startMerge(pair: Schemas['OrganizationDuplicatePair']) {
		merging = { kept: pair.a, merged: pair.b };
		mergeOpen = true;
	}
	const mergeOrgs = () =>
		api('/organizations/merge', {
			method: 'POST',
			body: {
				kept_id: merging!.kept.id ?? '',
				merged_id: merging!.merged.id ?? ''
			} satisfies Schemas['OrganizationMergeRequest']
		});

	let error = $state<string | null>(null);
	async function different(pair: Schemas['DuplicatePair']) {
		error = null;
		try {
			await api('/persons/not-duplicates', {
				method: 'POST',
				body: { person_id: pair.a.id, other_person_id: pair.b.id } satisfies Schemas['PersonPair']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<svelte:head>
	<title>{m.dup_title()} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=persone` }]}
	title={m.dup_title()}
	description={m.dup_description()}
/>

{#if error}<ErrorAlert message={error} />{/if}

<div class="flex flex-col gap-6">
	<PageSection bare title={m.nav_people()} count={data.pairs.length}>
		{#if data.pairs.length === 0}
			<EmptyState title={m.dup_empty()} />
		{:else}
			<div class="flex flex-col gap-3">
				{#each data.pairs as pair (pair.a.id + pair.b.id)}
					<Card.Root>
						<Card.Content class="flex flex-col gap-3">
							<div class="flex flex-wrap gap-1">
								{#each pair.reasons as r (r)}
									<Badge variant="secondary">{reason[r]?.() ?? r}</Badge>
								{/each}
							</div>
							{#each [pair.a, pair.b] as p (p.id)}
								<div class="flex flex-col">
									<a
										class="font-medium underline-offset-4 hover:underline"
										href={resolve('/(app)/persone/[id]', { id: p.id })}
										>{p.last_name} {p.first_name}</a
									>
									<span class="text-xs text-muted-foreground">{details(p)}</span>
								</div>
							{/each}
						</Card.Content>
						<Card.Footer class="flex flex-wrap gap-2">
							<Button
								variant="outline"
								href={`${resolve('/(app)/persone/unisci')}?a=${pair.a.id}&b=${pair.b.id}`}
							>
								{m.dup_merge()}
							</Button>
							<Button variant="ghost" onclick={() => different(pair)}>{m.dup_different()}</Button>
						</Card.Footer>
					</Card.Root>
				{/each}
			</div>
		{/if}
	</PageSection>

	<!-- «Doppioni» dalla scheda di un'organizzazione arriva qui -->
	<div id="organizzazioni" class="scroll-mt-28">
		<PageSection bare title={m.nav_organizations()} count={data.organizations.length}>
			{#if data.organizations.length === 0}
				<EmptyState title={m.dup_empty()} />
			{:else}
				<div class="flex flex-col gap-3">
					{#each data.organizations as pair (`${pair.a.id}-${pair.b.id}`)}
						<Card.Root>
							<Card.Content class="flex flex-col gap-3">
								<Badge variant="secondary" class="self-start"
									>{reason[pair.reason]?.() ?? pair.reason}</Badge
								>
								{#each [pair.a, pair.b] as o (o.id)}
									<div class="flex flex-col">
										<a
											class="font-medium underline-offset-4 hover:underline"
											href={resolve('/(app)/organizzazioni/[id]', { id: o.id ?? '' })}>{o.name}</a
										>
										<span class="text-xs text-muted-foreground">{orgDetails(o)}</span>
									</div>
								{/each}
							</Card.Content>
							<Card.Footer class="flex flex-wrap gap-2">
								<Button variant="outline" onclick={() => startMerge(pair)}>{m.dup_merge()}</Button>
							</Card.Footer>
						</Card.Root>
					{/each}
				</div>
			{/if}
		</PageSection>
	</div>
</div>

<FormDialog
	bind:open={mergeOpen}
	title={m.org_merge_title()}
	description={m.org_merge_description()}
	submitLabel={m.merge_confirm()}
	onsubmit={mergeOrgs}
>
	{#if merging}
		<dl class="grid grid-cols-[auto_1fr] items-baseline gap-x-4 gap-y-2 text-sm">
			<dt class="text-muted-foreground">{m.merge_kept()}</dt>
			<dd class="font-medium">{merging.kept.name}</dd>
			<dt class="text-muted-foreground">{m.merge_merged()}</dt>
			<dd>{merging.merged.name}</dd>
		</dl>
		<Button
			variant="ghost"
			size="sm"
			class="self-start"
			onclick={() => (merging = merging && { kept: merging.merged, merged: merging.kept })}
		>
			<ArrowUpDownIcon data-icon="inline-start" />
			{m.merge_swap()}
		</Button>
	{/if}
</FormDialog>
