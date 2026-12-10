<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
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
	const when = (d: string) =>
		new Date(d).toLocaleString(getLocale(), { dateStyle: 'short', timeStyle: 'medium' });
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
			await api(`/webhooks/${id}/test`, { method: 'POST' });
			setTimeout(() => invalidateAll(), 1500);
		} catch (e) {
			fail(e);
		}
	}
</script>

<svelte:head><title>{m.wh_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.wh_title()} description={m.wh_description()}>
	<Button href={resolve('/(app)/impostazioni/webhook/[id]', { id: 'nuovo' })}>
		<PlusIcon data-icon="inline-start" />
		{m.wh_new()}
	</Button>
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}
<div class="grid gap-4 lg:grid-cols-2">
	{#if data.webhooks.subscriptions.length === 0}
		<p class="text-sm text-muted-foreground">{m.wh_none()}</p>
	{/if}
	{#each data.webhooks.subscriptions as w (w.id)}
		{@const space = spaceName((w.filters as Record<string, string>).space_id)}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{w.name}</h2></Card.Title>
				<Card.Description>
					{[
						events[w.event_type]?.() ?? w.event_type,
						w.anchor ? timing(w.offset_minutes, w.anchor) : null,
						space
					]
						.filter(Boolean)
						.join(' · ')}
				</Card.Description>
				<Card.Action class="flex gap-1">
					{#if !w.active}<Badge variant="outline">{m.wh_inactive()}</Badge>{/if}
					<Button size="sm" variant="ghost" onclick={() => test(w.id)}>{m.wh_test()}</Button>
					<Button
						size="sm"
						variant="ghost"
						href={resolve('/(app)/impostazioni/webhook/[id]', { id: w.id })}>{m.edit()}</Button
					>
				</Card.Action>
			</Card.Header>
			<Card.Content class="font-mono text-xs break-all text-muted-foreground">{w.url}</Card.Content>
		</Card.Root>
	{/each}
</div>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.wh_log()}</h2></Card.Title>
		<Card.Description>{m.wh_log_hint()}</Card.Description>
		<Card.Action>
			<Button size="sm" variant="ghost" onclick={() => invalidateAll()}>{m.exp_refresh()}</Button>
		</Card.Action>
	</Card.Header>
	<Card.Content>
		{#if data.webhooks.deliveries.length === 0}
			<p class="text-sm text-muted-foreground">{m.wh_no_deliveries()}</p>
		{:else}
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head>{m.wh_when()}</Table.Head>
						<Table.Head>{m.wh_name()}</Table.Head>
						<Table.Head>{m.wh_event()}</Table.Head>
						<Table.Head>{m.wh_outcome()}</Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each data.webhooks.deliveries as d (d.id)}
						<Table.Row>
							<Table.Cell class="tabular-nums">{when(d.scheduled_at)}</Table.Cell>
							<Table.Cell>{d.subscription_name}</Table.Cell>
							<Table.Cell>{events[d.event_type]?.() ?? d.event_type}</Table.Cell>
							<Table.Cell>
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
											: [
													d.response_code,
													d.duration_ms != null ? `${d.duration_ms} ms` : null,
													d.error
												]
										)
											.filter((x) => x != null && x !== '')
											.join(' · ')}
									</span>
								</div>
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		{/if}
	</Card.Content>
</Card.Root>

<InboundCard hooks={data.inbound} lists={data.lists} />
