<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Apre il recupero dell'accesso di un ente rimasto senza amministratori. */
	let { tenant = $bindable() }: { tenant: { id: string; name: string } | null } = $props();

	const blank = (): Schemas['AccessRecoveryInput'] => ({
		representative_name: '',
		representative_tax_code: '',
		document_checked: false,
		minutes: '',
		new_admin_first_name: '',
		new_admin_last_name: '',
		new_admin_email: '',
		wait_days: 7
	});
	let form = $state(blank());
	// l'ultimo ente resta nel titolo mentre la finestra si chiude
	let last = $state<{ id: string; name: string } | null>(null);
	$effect(() => {
		if (tenant) {
			last = tenant;
			form = blank();
		}
	});
</script>

<FormDialog
	bind:open={() => tenant !== null, (o) => !o && (tenant = null)}
	title={m.arec_title({ name: last?.name ?? '' })}
	description={m.arec_hint()}
	submitLabel={m.arec_open()}
	onsubmit={() => api(`/platform/tenants/${last!.id}/recovery`, { method: 'POST', body: form })}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="rc-rep">{m.arec_representative()}</Field.FieldLabel>
				<Input id="rc-rep" required bind:value={form.representative_name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rc-cf">{m.arec_tax_code()}</Field.FieldLabel>
				<Input
					id="rc-cf"
					required
					minlength={16}
					maxlength={16}
					bind:value={form.representative_tax_code}
				/>
			</Field.Field>
		</div>
		<Field.Field orientation="horizontal">
			<Checkbox id="rc-doc" bind:checked={form.document_checked} />
			<Field.FieldLabel for="rc-doc">{m.arec_document()}</Field.FieldLabel>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rc-min">{m.arec_minutes()}</Field.FieldLabel>
			<Textarea id="rc-min" rows={3} required minlength={20} bind:value={form.minutes} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="rc-first">{m.arec_first_name()}</Field.FieldLabel>
				<Input id="rc-first" required bind:value={form.new_admin_first_name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rc-last">{m.arec_last_name()}</Field.FieldLabel>
				<Input id="rc-last" required bind:value={form.new_admin_last_name} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="rc-email">{m.arec_email()}</Field.FieldLabel>
			<Input id="rc-email" type="email" required bind:value={form.new_admin_email} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rc-wait">{m.arec_wait()}</Field.FieldLabel>
			<NumberField id="rc-wait" min={3} max={30} bind:value={form.wait_days} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
