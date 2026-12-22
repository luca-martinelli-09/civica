<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { api, errorText, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { dateTime as when } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Segnalazioni riservate: chiunque scrive al responsabile della protezione, anche senza nome;
	 * il responsabile in carica le legge qui.
	 */
	let channels = $state<Schemas['ReportChannel'][]>([]);
	let reports = $state<Schemas['Report'][]>([]);
	const load = async () => {
		channels = await api<Schemas['ReportChannel'][]>('/portal/safeguarding');
		reports = channels.some((c) => c.is_officer)
			? await api<Schemas['Report'][]>('/safeguarding-reports')
			: [];
	};
	let loadError = $state<string | null>(null);
	$effect(() => {
		loadError = null;
		load().catch((e) => {
			// senza il permesso la card non c'è; un altro errore si dice
			if (e instanceof ApiError && e.status === 403) channels = [];
			else loadError = errorText(e);
		});
	});
	const statuses: Record<string, () => string> = {
		received: m.safeguarding_received,
		in_progress: m.safeguarding_in_progress,
		closed: m.safeguarding_closed
	};

	let open = $state(false);
	let sent = $state(false);
	let form = $state({ entity: '', body: '', anonymous: false });
	function start() {
		form = { entity: channels[0]?.legal_entity_id ?? '', body: '', anonymous: false };
		sent = false;
		open = true;
	}
	async function submit() {
		await api('/portal/safeguarding-reports', {
			method: 'POST',
			body: {
				legal_entity_id: form.entity,
				body: form.body,
				anonymous: form.anonymous
			} satisfies Schemas['ReportInput']
		});
		sent = true;
	}

	// lettura del responsabile
	let error = $state<string | null>(null);
	let reading = $state<Schemas['ReportDetail'] | null>(null);
	let readOpen = $state(false);
	async function read(id: string) {
		error = null;
		try {
			reading = await api<Schemas['ReportDetail']>(`/safeguarding-reports/${id}`);
			readOpen = true;
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	let confirmation = $state<Confirmation | null>(null);
	const setStatus = (status: string, action: string) =>
		(confirmation = {
			title: action,
			action,
			run: async () => {
				await api(`/safeguarding-reports/${reading!.id}/status`, {
					method: 'POST',
					body: { status } satisfies Schemas['ReportStatus']
				});
				readOpen = false;
				await load();
			}
		});
	const channel = $derived(channels.find((c) => c.legal_entity_id === form.entity));
</script>

{#if loadError}<ErrorAlert message={loadError} />{/if}
{#if channels.length}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.safeguarding_report_title()}</h2></Card.Title>
			<Card.Description>
				{m.safeguarding_report_hint({ name: channels[0].officer_name })}
				{#if channels[0].contact_email}· {channels[0].contact_email}{/if}
			</Card.Description>
			<Card.Action>
				<Button size="sm" variant="outline" onclick={start}>{m.safeguarding_report_new()}</Button>
			</Card.Action>
		</Card.Header>
		{#if sent}
			<Card.Content>
				<p class="text-sm" role="status">{m.safeguarding_report_sent()}</p>
			</Card.Content>
		{/if}
		{#if channels.some((c) => c.is_officer)}
			<Card.Content class="flex flex-col gap-2">
				{#if error}<ErrorAlert message={error} />{/if}
				<h3 class="text-sm font-medium">{m.safeguarding_reports()}</h3>
				{#if reports.length === 0}
					<p class="text-sm text-muted-foreground">{m.safeguarding_no_reports()}</p>
				{/if}
				<ul class="flex flex-col divide-y rounded-md border">
					{#each reports as r (r.id)}
						<li class="flex flex-wrap items-center gap-2 p-3 text-sm">
							<span class="flex-1">
								<span class="block font-medium">
									{r.reporter_name ?? m.safeguarding_anonymous()}
								</span>
								<span class="text-muted-foreground">{when(r.submitted_at)}</span>
							</span>
							<Badge variant={r.status === 'received' ? 'default' : 'secondary'}>
								{statuses[r.status]?.()}
							</Badge>
							<Button size="sm" variant="ghost" onclick={() => read(r.id)}>
								{m.safeguarding_read()}
							</Button>
						</li>
					{/each}
				</ul>
			</Card.Content>
		{/if}
	</Card.Root>
{/if}

<FormDialog
	bind:open
	title={m.safeguarding_report_new()}
	description={m.safeguarding_report_dialog_hint()}
	onsubmit={submit}
>
	<Field.FieldGroup>
		{#if channels.length > 1}
			<Field.Field>
				<Field.FieldLabel for="sr-entity">{m.safeguarding_entity()}</Field.FieldLabel>
				<Choice
					id="sr-entity"
					items={channels.map((c) => ({ value: c.legal_entity_id, label: c.legal_entity_name }))}
					bind:value={form.entity}
				/>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="sr-body">{m.safeguarding_report_body()}</Field.FieldLabel>
			<Textarea id="sr-body" rows={7} required bind:value={form.body} />
			{#if channel}
				<Field.FieldDescription>
					{m.safeguarding_report_reader({ name: channel.officer_name })}
				</Field.FieldDescription>
			{/if}
		</Field.Field>
		<label class="flex min-h-11 items-center gap-3 text-sm">
			<Checkbox bind:checked={form.anonymous} />
			{m.safeguarding_anonymous_hint()}
		</label>
	</Field.FieldGroup>
</FormDialog>

<Dialog.Root bind:open={readOpen}>
	<Dialog.Content class="sm:max-w-lg">
		<Dialog.Header>
			<Dialog.Title>{reading?.reporter_name ?? m.safeguarding_anonymous()}</Dialog.Title>
			<Dialog.Description>
				{reading ? `${reading.legal_entity_name} · ${when(reading.submitted_at)}` : ''}
			</Dialog.Description>
		</Dialog.Header>
		<p class="text-sm whitespace-pre-line">{reading?.body}</p>
		<Dialog.Footer>
			{#if reading?.status === 'received'}
				<Button variant="outline" onclick={() => setStatus('in_progress', m.safeguarding_take())}>
					{m.safeguarding_take()}
				</Button>
			{/if}
			{#if reading?.status !== 'closed'}
				<Button onclick={() => setStatus('closed', m.safeguarding_close())}
					>{m.safeguarding_close()}</Button
				>
			{/if}
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>

<ConfirmDialog bind:confirmation />
