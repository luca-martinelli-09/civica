<script lang="ts">
	import { untrack } from 'svelte';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormLayout from '#lib/components/app/form-layout.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { events } from '../events.js';
	import type { PageProps } from './$types';

	/** Nuovo webhook o modifica: dove chiama, per quale evento e quando. */
	let { data }: PageProps = $props();

	// lo stato del modulo nasce dal webhook caricato e poi vive per conto suo
	const w = untrack(() => data.webhook);
	const filters = (w?.filters ?? {}) as Record<string, string>;
	let form = $state({
		name: w?.name ?? '',
		event: w?.event_type ?? 'booking.time',
		anchor: w?.anchor ?? 'start',
		offset: w?.offset_minutes ?? -5,
		space: filters.space_id ?? '',
		url: w?.url ?? '',
		delay: w?.max_delay_minutes ?? 60,
		active: w?.active ?? true
	});
	// il segreto si mostra una volta sola, appena creato il webhook
	let secret = $state<string | null>(null);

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
		if (w) {
			await api(`/webhooks/${w.id}`, { method: 'PUT', body });
		} else {
			const created = await api<Schemas['CreatedWebhook']>('/webhooks', { method: 'POST', body });
			secret = created.secret;
		}
	}
	const back = resolve('/(app)/impostazioni/webhook');
	const title = w ? m.wh_edit() : m.wh_new();
	const crumbs = [
		{ label: m.nav_settings(), href: resolve('/(app)/impostazioni/organizzazione') },
		{ label: m.wh_title(), href: back }
	];
</script>

<svelte:head><title>{title} · {m.app_name()}</title></svelte:head>

{#if secret}
	<FormLayout {title} {crumbs} description={m.wh_dialog_hint()}>
		<Alert.Root>
			<Alert.Title>{m.wh_secret_title()}</Alert.Title>
			<Alert.Description>
				<p>{m.wh_secret_hint()}</p>
				<code class="mt-1 block font-mono text-xs break-all">{secret}</code>
			</Alert.Description>
		</Alert.Root>
		<div><Button href={back}>{m.wh_title()}</Button></div>
	</FormLayout>
{:else}
	<!-- un webhook nuovo resta sulla pagina per mostrare il segreto -->
	<FormPage
		{title}
		{crumbs}
		description={m.wh_dialog_hint()}
		cancelHref={back}
		doneHref={w ? back : undefined}
		onsubmit={save}
	>
		<FormSection title={m.booking_section_general()}>
			<Field.Field>
				<Field.FieldLabel for="wh-name">{m.wh_name()}</Field.FieldLabel>
				<Input id="wh-name" required bind:value={form.name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="wh-delay">{m.wh_delay()}</Field.FieldLabel>
				<Input id="wh-delay" type="number" min="1" bind:value={form.delay} />
			</Field.Field>
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="wh-url">{m.wh_url()}</Field.FieldLabel>
				<Input id="wh-url" type="url" required placeholder="https://" bind:value={form.url} />
				<Field.FieldDescription>{m.wh_url_hint()}</Field.FieldDescription>
			</Field.Field>
			<SwitchField
				id="wh-active"
				class="md:col-span-2"
				label={m.wh_active()}
				bind:checked={form.active}
			/>
		</FormSection>

		<FormSection title={m.wh_section_trigger()}>
			<Field.Field>
				<Field.FieldLabel for="wh-event">{m.wh_event()}</Field.FieldLabel>
				<Choice
					id="wh-event"
					items={data.catalog.map((e) => ({ value: e, label: events[e]?.() ?? e }))}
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
		</FormSection>
	</FormPage>
{/if}
