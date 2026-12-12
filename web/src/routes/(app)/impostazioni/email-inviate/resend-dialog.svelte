<script lang="ts">
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { api, type Schemas } from '#lib/api.js';
	import { toast } from '#lib/toast.svelte.js';
	import { m } from '#lib/paraglide/messages.js';

	/** «Reinvia»: allo stesso indirizzo, a un altro o a più di uno, uno per riga. */
	let {
		email = $bindable(),
		ondone
	}: { email: Schemas['SentEmail'] | null; ondone: () => unknown } = $props();

	let recipients = $state('');
	$effect(() => {
		if (email) recipients = email.recipient;
	});

	async function submit() {
		const sent = await api<Schemas['ResentEmail'][]>(`/sent-emails/${email?.id}/resend`, {
			method: 'POST',
			body: {
				recipients: recipients
					.split(/[\n,;]/)
					.map((r) => r.trim())
					.filter(Boolean)
			} satisfies Schemas['ResendInput']
		});
		const skipped = sent.filter((s) => s.status === 'skipped').map((s) => s.recipient);
		if (skipped.length) toast(m.se_resend_skipped({ recipients: skipped.join(', ') }));
		await ondone();
	}
</script>

<FormDialog
	bind:open={() => email !== null, (o) => !o && (email = null)}
	title={m.se_resend_title()}
	description={email?.resend === 'document' ? m.se_resend_document_hint() : m.se_resend_hint()}
	submitLabel={m.se_resend()}
	doneMessage={m.se_resend_done()}
	onsubmit={submit}
>
	<Field.Field>
		<Field.FieldLabel for="resend-recipients">{m.se_resend_recipients()}</Field.FieldLabel>
		<Textarea id="resend-recipients" rows={4} required bind:value={recipients} />
	</Field.Field>
</FormDialog>
