<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import ContactPicker, { type Contact } from './contact-picker.svelte';

	/** Registra (o corregge) un contatto avuto con una o più persone e organizzazioni. */
	let {
		open = $bindable(false),
		parties = [],
		log = null,
		taskId = null,
		defaultSubject = '',
		cancelLabel = m.cancel()
	}: {
		open?: boolean;
		/** Chi è già coinvolto all'apertura (la scheda da cui si parte). */
		parties?: Contact[];
		/** Il contatto da correggere; senza, se ne registra uno nuovo. */
		log?: Schemas['ContactLog'] | null;
		/** La cosa da fare a cui collegare un contatto nuovo; in modifica resta quella del contatto. */
		taskId?: string | null;
		/** L'oggetto già scritto in un contatto nuovo. */
		defaultSubject?: string;
		cancelLabel?: string;
	} = $props();

	const today = () => new Date().toISOString().slice(0, 10);
	let channels = $state<Schemas['Channel'][]>([]);
	let channel = $state('');
	let contactedOn = $state(today());
	let subject = $state('');
	let outcome = $state('');
	let who = $state<Contact[]>([]);
	let loadError = $state<string | null>(null);

	$effect(() => {
		if (!open) return;
		loadError = null;
		contactedOn = log?.contacted_on ?? today();
		subject = log?.subject ?? defaultSubject;
		outcome = log?.outcome ?? '';
		who = log
			? log.parties.map((p) => ({
					kind: p.person_id ? 'person' : 'organization',
					id: (p.person_id ?? p.organization_id) as string,
					name: p.name
				}))
			: [...parties];
		channel = log?.channel ?? '';
		api<Schemas['Channel'][]>('/contact-channels')
			.then((list) => {
				channels = list;
				if (!channel) channel = list[0]?.code ?? '';
			})
			.catch((e) => (loadError = e instanceof ApiError ? e.message : m.error_internal()));
	});

	const add = (c: Contact) => {
		if (!who.some((w) => w.kind === c.kind && w.id === c.id)) who = [...who, c];
	};

	function save() {
		if (loadError) return Promise.reject(new Error(loadError));
		const body = {
			channel,
			contacted_on: contactedOn,
			subject,
			outcome: outcome || null,
			task_id: log ? (log.task_id ?? null) : taskId,
			persons: who.filter((w) => w.kind === 'person').map((w) => w.id),
			organizations: who.filter((w) => w.kind === 'organization').map((w) => w.id)
		} satisfies Schemas['ContactLogInput'];
		return log
			? api(`/contact-logs/${log.id}`, { method: 'PUT', body })
			: api('/contact-logs', { method: 'POST', body });
	}
</script>

<FormDialog
	bind:open
	title={log ? m.contacts_log_edit() : m.contacts_log_add()}
	description={m.contacts_log_description()}
	{cancelLabel}
	onsubmit={save}
>
	{#if loadError}<ErrorAlert message={loadError} />{/if}
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="log-channel">{m.contacts_log_channel()}</Field.FieldLabel>
				<Choice
					id="log-channel"
					required
					items={channels.map((c) => ({ value: c.code, label: c.label }))}
					bind:value={channel}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="log-date">{m.contacts_log_date()}</Field.FieldLabel>
				<DatePicker id="log-date" required bind:value={contactedOn} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="log-subject">{m.contacts_log_subject()}</Field.FieldLabel>
			<Input id="log-subject" required bind:value={subject} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="log-outcome">{m.contacts_log_outcome()}</Field.FieldLabel>
			<Textarea id="log-outcome" rows={3} bind:value={outcome} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="log-who">{m.contacts_log_parties()}</Field.FieldLabel>
			<div class="flex flex-wrap gap-1">
				{#each who as w (`${w.kind}:${w.id}`)}
					<Badge variant="secondary" class="gap-1">
						{w.name}
						<Button
							variant="ghost"
							size="icon"
							class="size-4"
							aria-label={m.contacts_log_party_remove({ name: w.name })}
							onclick={() => (who = who.filter((x) => x !== w))}
						>
							<XIcon class="size-3" />
						</Button>
					</Badge>
				{/each}
			</div>
			<ContactPicker id="log-who" onpick={add} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
