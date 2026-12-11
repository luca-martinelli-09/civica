<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { number } from '#lib/format.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Rete di enti: la capofila vede solo gli aggregati che ogni ente aderente le concede. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	const fail = (e: unknown) =>
		(error =
			e instanceof ApiError
				? [e.message, e.detail].filter(Boolean).join(' · ')
				: m.error_internal());
	async function act(fn: () => Promise<unknown>) {
		error = null;
		try {
			await fn();
			await invalidateAll();
		} catch (e) {
			fail(e);
		}
	}

	const shareLabels: Record<string, () => string> = {
		members: m.net_share_members,
		enrollments: m.net_share_enrollments,
		revenue: m.net_share_revenue
	};
	const statuses: Record<string, () => string> = {
		invited: m.net_status_invited,
		active: m.net_status_active,
		left: m.net_status_left
	};

	let name = $state('');
	let slug = $state('');
	// aggregati scelti per ogni rete, partendo da quelli già concessi
	let chosen = $derived<Record<string, string[]>>(
		Object.fromEntries(data.memberships.map((x) => [x.network_id, [...x.shares]]))
	);
	const toggle = (network: string, share: string, on: boolean) =>
		(chosen = {
			...chosen,
			[network]: on
				? [...(chosen[network] ?? []), share]
				: (chosen[network] ?? []).filter((s) => s !== share)
		});
	const num = (v: number | null | undefined) => (v == null ? '—' : number(v));
	const cents = (v: number | null | undefined) => (v == null ? '—' : money(v));
	let ask = $state<Confirmation | null>(null);

	type Member = NonNullable<PageProps['data']['network']>['members'][number];
	const columns = $derived<Column<Member>[]>([
		{ label: m.net_tenant(), cell: nameCell, primary: true },
		{ label: m.net_status(), cell: statusCell, end: true },
		{
			label: m.net_share_members(),
			cell: membersCell,
			right: true,
			total: num(data.network?.totals.members)
		},
		{
			label: m.net_share_enrollments(),
			cell: enrollmentsCell,
			right: true,
			total: num(data.network?.totals.enrollments)
		},
		{
			label: m.net_share_revenue(),
			cell: revenueCell,
			right: true,
			total: cents(data.network?.totals.revenue_cents)
		}
	]);
</script>

{#snippet nameCell(t: Member)}
	<span class="block font-medium">{t.name}</span>
	<span class="text-xs text-muted-foreground">{t.slug}</span>
{/snippet}
{#snippet statusCell(t: Member)}
	<Badge variant={t.status === 'active' ? 'secondary' : 'outline'}
		>{statuses[t.status]?.() ?? t.status}</Badge
	>
{/snippet}
{#snippet membersCell(t: Member)}{num(t.aggregates.members)}{/snippet}
{#snippet enrollmentsCell(t: Member)}{num(t.aggregates.enrollments)}{/snippet}
{#snippet revenueCell(t: Member)}{cents(t.aggregates.revenue_cents)}{/snippet}

<svelte:head>
	<title>{m.net_title()} · {m.app_name()}</title>
</svelte:head>

<PageHeader title={m.net_title()} description={m.net_description()} />

<div class="flex flex-col gap-4">
	{#if error}<ErrorAlert message={error} />{/if}

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{data.network?.name ?? m.net_own()}</h2></Card.Title>
			<Card.Description>{m.net_own_hint()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-4">
			{#if !data.network}
				<form
					class="flex flex-wrap items-end gap-2"
					onsubmit={(e) => {
						e.preventDefault();
						act(() => api('/network', { method: 'POST', body: { name } }));
					}}
				>
					<Field.Field class="max-w-sm">
						<Field.FieldLabel for="net-name">{m.net_name()}</Field.FieldLabel>
						<Input id="net-name" required bind:value={name} />
					</Field.Field>
					<Button type="submit">{m.net_create()}</Button>
				</form>
			{:else}
				{#if data.network.members.length}
					<DataTable
						rows={data.network.members}
						key={(t) => t.tenant_id}
						name={(t) => t.name}
						label={m.net_tenant()}
						{columns}
						showTotals
						totalLabel={m.net_totals()}
					/>
					<p class="text-sm text-muted-foreground">{m.net_dash_hint()}</p>
				{/if}
				<form
					class="flex flex-wrap items-end gap-2"
					onsubmit={(e) => {
						e.preventDefault();
						act(() =>
							api('/network/invitations', {
								method: 'POST',
								body: { slug } satisfies Schemas['NetworkInvite']
							}).then(() => (slug = ''))
						);
					}}
				>
					<Field.Field class="max-w-sm">
						<Field.FieldLabel for="net-slug">{m.net_invite_slug()}</Field.FieldLabel>
						<Input id="net-slug" required bind:value={slug} />
					</Field.Field>
					<Button type="submit" variant="outline">{m.net_invite()}</Button>
				</form>
			{/if}
		</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.net_joined()}</h2></Card.Title>
			<Card.Description>{m.net_joined_hint()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-4">
			{#each data.memberships.filter((x) => x.status !== 'left') as n (n.network_id)}
				<Field.FieldSet>
					<Field.FieldLegend>
						{n.network_name} · {n.owner_name}
						<Badge variant="outline">{statuses[n.status]?.() ?? n.status}</Badge>
					</Field.FieldLegend>
					<Field.FieldGroup class="gap-2">
						{#each Object.entries(shareLabels) as [share, label] (share)}
							<Field.Field orientation="horizontal">
								<Checkbox
									id={`${n.network_id}-${share}`}
									checked={chosen[n.network_id]?.includes(share)}
									onCheckedChange={(v) => toggle(n.network_id, share, v === true)}
								/>
								<Field.FieldLabel for={`${n.network_id}-${share}`}>{label()}</Field.FieldLabel>
							</Field.Field>
						{/each}
					</Field.FieldGroup>
					<div class="flex gap-2">
						<Button
							onclick={() =>
								act(() =>
									api(`/network-memberships/${n.network_id}`, {
										method: 'PUT',
										body: { shares: chosen[n.network_id] ?? [] } satisfies Schemas['NetworkConsent']
									})
								)}>{n.status === 'invited' ? m.net_accept() : m.save()}</Button
						>
						<Button
							variant="ghost"
							onclick={() => {
								const leave = () =>
									act(() => api(`/network-memberships/${n.network_id}`, { method: 'DELETE' }));
								// rifiutare un invito non toglie nulla; uscire da una rete sì
								if (n.status === 'invited') leave();
								else ask = { title: m.net_leave(), run: leave };
							}}>{n.status === 'invited' ? m.net_decline() : m.net_leave()}</Button
						>
					</div>
				</Field.FieldSet>
			{:else}
				<EmptyState title={m.net_none()} />
			{/each}
		</Card.Content>
	</Card.Root>
</div>

<ConfirmDialog bind:confirmation={ask} />
