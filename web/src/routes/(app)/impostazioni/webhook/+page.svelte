<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { dateTime as when } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { events } from './events.js';
	import InboundCard from './inbound-card.svelte';
	import type { PageProps } from './$types';

	/** Webhook verso luci, porte e gestionali: eventi istantanei o a tempo, firmati, con il registro. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	const fail = (e: unknown) =>
		(error =
			e instanceof ApiError
				? [e.message, e.detail].filter(Boolean).join(' · ')
				: m.error_internal());
	const statuses: Record<string, () => string> = {
		pending: m.wh_status_pending,
		sent: m.wh_status_sent,
		failed: m.wh_status_failed,
		cancelled: m.wh_status_cancelled,
		skipped: m.wh_status_skipped
	};
	const timing = (minutes: number, anchor: string) =>
		(anchor === 'end'
			? minutes < 0
				? m.wh_before_end
				: m.wh_after_end
			: minutes < 0
				? m.wh_before_start
				: m.wh_after_start)({ minutes: Math.abs(minutes) });
	const spaceName = (id: string | undefined) => data.spaces.find((s) => s.id === id)?.name;

	async function test(id: string) {
		error = null;
		try {
			await api(`/webhooks/${id}/tests`, { method: 'POST' });
			setTimeout(() => reload(), 1500);
		} catch (e) {
			fail(e);
		}
	}

	type Sub = PageProps['data']['webhooks']['subscriptions'][number];
	type Del = PageProps['data']['webhooks']['deliveries'][number];
	const subColumns: Column<Sub>[] = [
		{ label: m.wh_name(), cell: subNameCell, primary: true },
		{ label: m.wh_event(), cell: subEventCell },
		{ label: m.wh_url(), cell: urlCell, from: 'lg' }
	];
	const logColumns: Column<Del>[] = [
		{ label: m.wh_when(), cell: whenCell, primary: true },
		{ label: m.wh_name(), cell: logNameCell },
		{ label: m.wh_event(), cell: logEventCell, from: 'lg' },
		{ label: m.wh_outcome(), cell: outcomeCell, end: true }
	];
</script>

{#snippet subNameCell(w: Sub)}
	<span class="flex flex-wrap items-center gap-2">
		<span class="font-medium">{w.name}</span>
		{#if !w.active}<Badge variant="outline">{m.wh_inactive()}</Badge>{/if}
	</span>
{/snippet}
{#snippet subEventCell(w: Sub)}
	{@const space = spaceName((w.filters as Record<string, string>).space_id)}
	{[
		events[w.event_type]?.() ?? w.event_type,
		w.anchor ? timing(w.offset_minutes, w.anchor) : null,
		space
	]
		.filter(Boolean)
		.join(' · ')}
{/snippet}
{#snippet urlCell(w: Sub)}<span class="font-mono text-xs break-all">{w.url}</span>{/snippet}
{#snippet subMenu(w: Sub)}
	<RowMenu
		name={w.name}
		actions={[
			{ label: m.wh_test(), onselect: () => test(w.id) },
			{ label: m.edit(), href: resolve('/(app)/impostazioni/webhook/[id]', { id: w.id }) }
		]}
		remove={{ run: () => api(`/webhooks/${w.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}
{#snippet whenCell(d: Del)}<span class="tabular-nums">{when(d.scheduled_at)}</span>{/snippet}
{#snippet logNameCell(d: Del)}{d.subscription_name}{/snippet}
{#snippet logEventCell(d: Del)}{events[d.event_type]?.() ?? d.event_type}{/snippet}
{#snippet outcomeCell(d: Del)}
	<div class="flex flex-wrap items-center gap-2">
		<Badge
			variant={d.status === 'failed'
				? 'destructive'
				: d.status === 'sent'
					? 'secondary'
					: 'outline'}
		>
			{statuses[d.status]?.() ?? d.status}
		</Badge>
		<span class="text-xs text-muted-foreground">
			<!-- una consegna riprogrammata non mostra l'esito di quella vecchia -->
			{(d.status === 'pending' && d.attempts === 0
				? []
				: [d.response_code, d.duration_ms != null ? `${d.duration_ms} ms` : null, d.error]
			)
				.filter((x) => x != null && x !== '')
				.join(' · ')}
		</span>
	</div>
{/snippet}

<svelte:head><title>{m.wh_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.wh_title()} description={m.wh_description()}>
	<Button href={resolve('/(app)/impostazioni/webhook/[id]', { id: 'nuovo' })}>
		<PlusIcon data-icon="inline-start" />
		{m.wh_new()}
	</Button>
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}
<DataTable
	rows={data.webhooks.subscriptions}
	key={(w) => w.id}
	name={(w) => w.name}
	label={m.wh_title()}
	columns={subColumns}
	menu={subMenu}
	muted={(w) => !w.active}
	empty={{ title: m.wh_none() }}
/>

<PageSection bare title={m.wh_log()}>
	{#snippet description()}{m.wh_log_hint()}{/snippet}
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => reload()}>{m.exp_refresh()}</Button>
	{/snippet}
	<DataTable
		rows={data.webhooks.deliveries}
		key={(d) => d.id}
		label={m.wh_log()}
		columns={logColumns}
		empty={{ title: m.wh_no_deliveries() }}
	/>
</PageSection>

<InboundCard hooks={data.inbound} lists={data.lists} />
