<script lang="ts" module>
	/** Il documento da inviare: la risorsa dell'API (`/fiscal-documents/…`, `/estimates/…`) e il nome. */
	export type EmailTarget = { path: string; name: string };
</script>

<script lang="ts">
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Invio del PDF di un documento emesso: destinatario, oggetto e testo proposti, modificabili. */
	let { target = $bindable() }: { target: EmailTarget | null } = $props();

	let recipient = $state('');
	let subject = $state('');
	let body = $state('');
	let loadError = $state<string | null>(null);
	// l'ultimo documento scelto resta mostrato mentre la finestra si chiude
	let last = $state<EmailTarget | null>(null);
	$effect(() => {
		if (!target) return;
		const t = target;
		last = t;
		loadError = null;
		recipient = subject = body = '';
		api<Schemas['DocumentEmailDraft']>(`${t.path}/email`)
			.then((d) => {
				recipient = d.recipient ?? '';
				subject = d.subject;
				body = d.body;
			})
			.catch((e) => (loadError = e instanceof ApiError ? e.message : m.error_internal()));
	});

	const send = () =>
		api(`${last!.path}/email`, {
			method: 'POST',
			body: { recipient, subject, body } satisfies Schemas['DocumentEmailInput']
		});
</script>

<FormDialog
	bind:open={() => target !== null, (o) => !o && (target = null)}
	wide
	title={m.doc_email_title({ name: last?.name ?? '' })}
	description={m.doc_email_hint()}
	submitLabel={m.doc_email_send()}
	doneMessage={m.doc_email_sent()}
	onsubmit={send}
>
	{#if loadError}<ErrorAlert message={loadError} />{/if}
	<Field.Field>
		<Field.FieldLabel for="doc-email-to">{m.doc_email_to()}</Field.FieldLabel>
		<Input id="doc-email-to" type="email" required bind:value={recipient} />
		{#if !recipient && !loadError}
			<Field.FieldDescription>{m.doc_email_no_address()}</Field.FieldDescription>
		{/if}
	</Field.Field>
	<Field.Field>
		<Field.FieldLabel for="doc-email-subject">{m.doc_email_subject()}</Field.FieldLabel>
		<Input id="doc-email-subject" required maxlength={200} bind:value={subject} />
	</Field.Field>
	<Field.Field>
		<Field.FieldLabel for="doc-email-body">{m.doc_email_body()}</Field.FieldLabel>
		<Textarea id="doc-email-body" rows={7} required maxlength={5000} bind:value={body} />
	</Field.Field>
</FormDialog>
