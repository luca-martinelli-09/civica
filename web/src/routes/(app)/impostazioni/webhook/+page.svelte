<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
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
	const events: Record<string, () => string> = {
		'booking.time': m.wh_event_booking_time,
		'booking.created': m.wh_event_booking_created,
		'booking.updated': m.wh_event_booking_updated,
		'booking.cancelled': m.wh_event_booking_cancelled,
		'enrollment.created': m.wh_event_enrollment_created,
		'enrollment.status_changed': m.wh_event_enrollment_status,
		'payment.succeeded': m.wh_event_payment,
		'person.created': m.wh_event_person
	};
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

	let open = $state(false);
	let editing = $state<string | null>(null);
	let secret = $state<string | null>(null);
	type Form = {
		name: string;
		event: string;
		anchor: string;
		offset: number;
		space: string;
		url: string;
		delay: number;
		active: boolean;
	};
	let form = $state<Form>({
		name: '',
		event: 'booking.time',
		anchor: 'start',
		offset: -5,
		space: '',
		url: '',
		delay: 60,
		active: true
	});
	function start(w: Schemas['WebhookSubscription'] | null) {
		editing = w?.id ?? null;
		const filters = (w?.filters ?? {}) as Record<string, string>;
		form = w
			? {
					name: w.name,
					event: w.event_type,
					anchor: w.anchor ?? 'start',
					offset: w.offset_minutes,
					space: filters.space_id ?? '',
					url: w.url,
					delay: w.max_delay_minutes,
					active: w.active
				}
			: {
					name: '',
					event: 'booking.time',
					anchor: 'start',
					offset: -5,
					space: '',
					url: '',
					delay: 60,
					active: true
				};
		open = true;
	}
	async function save() {
		const timed = form.event === 'booking.time';
		const body = {
			name: form.name,
			event_type: form.event,
			anchor: timed ? form.anchor : null,
			offset_minutes: timed ? form.offset : 0,
			// lo schema descrive i filtri come oggetto libero
			filters: (form.space && form.event.startsWith('booking.')
				? { space_id: form.space }
				: {}) as Record<string, never>,
			url: form.url,
			max_delay_minutes: form.delay,
			active: form.active
		} satisfies Schemas['WebhookInput'];
		if (editing) {
			await api(`/webhooks/${editing}`, { method: 'PUT', body });
		} else {
			const created = await api<Schemas['CreatedWebhook']>('/webhooks', { method: 'POST', body });
			secret = created.secret;
		}
	}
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

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.wh_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.wh_description()}</p>
	</div>
	<Button onclick={() => start(null)}>
		<PlusIcon data-icon="inline-start" />
		{m.wh_new()}
	</Button>
</header>

{#if error}<ErrorAlert message={error} />{/if}
{#if secret}
	<Alert.Root>
		<Alert.Title>{m.wh_secret_title()}</Alert.Title>
		<Alert.Description>
			<p>{m.wh_secret_hint()}</p>
			<code class="mt-1 block font-mono text-xs break-all">{secret}</code>
		</Alert.Description>
	</Alert.Root>
{/if}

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
					<Button size="sm" variant="ghost" onclick={() => start(w)}>{m.edit()}</Button>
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

<FormDialog
	bind:open
	title={editing ? m.wh_edit() : m.wh_new()}
	description={m.wh_dialog_hint()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="wh-name">{m.wh_name()}</Field.FieldLabel>
			<Input id="wh-name" required bind:value={form.name} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="wh-event">{m.wh_event()}</Field.FieldLabel>
				<Choice
					id="wh-event"
					items={data.webhooks.catalog.map((e) => ({ value: e, label: events[e]?.() ?? e }))}
					bind:value={form.event}
				/>
			</Field.Field>
			{#if form.event.startsWith('booking.')}
				<Field.Field>
					<Field.FieldLabel for="wh-space">{m.wh_space()}</Field.FieldLabel>
					<Choice
						id="wh-space"
						items={[
							{ value: '', label: m.wh_any_space() },
							...data.spaces.map((s) => ({ value: s.id, label: s.name }))
						]}
						bind:value={form.space}
					/>
				</Field.Field>
			{/if}
			{#if form.event === 'booking.time'}
				<Field.Field>
					<Field.FieldLabel for="wh-anchor">{m.wh_anchor()}</Field.FieldLabel>
					<Choice
						id="wh-anchor"
						items={[
							{ value: 'start', label: m.wh_anchor_start() },
							{ value: 'end', label: m.wh_anchor_end() }
						]}
						bind:value={form.anchor}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="wh-offset">{m.wh_offset()}</Field.FieldLabel>
					<Input id="wh-offset" type="number" bind:value={form.offset} />
					<Field.FieldDescription>{m.wh_offset_hint()}</Field.FieldDescription>
				</Field.Field>
			{/if}
		</div>
		<Field.Field>
			<Field.FieldLabel for="wh-url">{m.wh_url()}</Field.FieldLabel>
			<Input id="wh-url" type="url" required placeholder="https://" bind:value={form.url} />
			<Field.FieldDescription>{m.wh_url_hint()}</Field.FieldDescription>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="wh-delay">{m.wh_delay()}</Field.FieldLabel>
				<Input id="wh-delay" type="number" min="1" bind:value={form.delay} />
			</Field.Field>
			<label class="flex min-h-11 items-center gap-3 self-end text-sm">
				<Checkbox bind:checked={form.active} />
				{m.wh_active()}
			</label>
		</div>
	</Field.FieldGroup>
</FormDialog>
