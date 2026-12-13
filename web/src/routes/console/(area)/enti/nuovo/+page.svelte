<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { legalForms } from '../../legal-forms.js';

	/** Un ente nuovo col primo amministratore, che riceve l'invito per scegliere la password. */
	let form = $state<Schemas['NewTenantInput']>({
		name: '',
		slug: '',
		legal_form: 'aps',
		tax_code: '',
		first_name: '',
		last_name: '',
		email: ''
	});
	// l'indirizzo si propone dal nome finché non lo si cambia a mano
	let touched = $state(false);
	$effect(() => {
		if (!touched)
			form.slug = form.name
				.toLowerCase()
				.normalize('NFD')
				.replace(/[̀-ͯ]/g, '')
				.replace(/[^a-z0-9]+/g, '-')
				.replace(/^-|-$/g, '')
				.slice(0, 30);
	});

	async function submit() {
		const created = await api<Schemas['CreatedTenant']>('/platform/tenants', {
			method: 'POST',
			body: form
		});
		await goto(resolve('/console/(area)/enti/[id]', { id: created.id }));
	}
</script>

<svelte:head><title>{m.console_new_tenant()} · {m.console_title()}</title></svelte:head>

<FormPage
	value={form}
	title={m.console_new_tenant()}
	description={m.console_new_tenant_hint()}
	crumbs={[{ label: m.console_nav_tenants(), href: resolve('/console/(area)') }]}
	submitLabel={m.console_create_tenant()}
	doneMessage={m.console_tenant_created()}
	cancelHref={resolve('/console/(area)')}
	onsubmit={submit}
>
	<FormSection title={m.console_tenant_data()}>
		<Field.Field>
			<Field.FieldLabel for="t-name">{m.signup_name()}</Field.FieldLabel>
			<Input id="t-name" name="name" required maxlength={200} bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="t-slug">{m.signup_slug()}</Field.FieldLabel>
			<Input
				id="t-slug"
				name="slug"
				required
				pattern={'[a-z0-9][a-z0-9-]{1,28}[a-z0-9]'}
				bind:value={form.slug}
				oninput={() => (touched = true)}
			/>
			<Field.FieldDescription
				>{m.console_slug_hint({ slug: form.slug || '…' })}</Field.FieldDescription
			>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="t-form">{m.signup_legal_form()}</Field.FieldLabel>
			<Choice
				id="t-form"
				items={legalForms.map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.legal_form}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="t-cf">{m.signup_tax_code()}</Field.FieldLabel>
			<Input
				id="t-cf"
				name="tax_code"
				required
				inputmode="numeric"
				pattern={'[0-9]{11}'}
				bind:value={form.tax_code}
			/>
		</Field.Field>
	</FormSection>
	<FormSection title={m.console_first_admin()} description={m.console_first_admin_hint()}>
		<Field.Field>
			<Field.FieldLabel for="t-first">{m.arec_first_name()}</Field.FieldLabel>
			<Input id="t-first" name="first_name" required bind:value={form.first_name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="t-last">{m.arec_last_name()}</Field.FieldLabel>
			<Input id="t-last" name="last_name" required bind:value={form.last_name} />
		</Field.Field>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="t-email">{m.login_email()}</Field.FieldLabel>
			<Input id="t-email" name="email" type="email" required bind:value={form.email} />
		</Field.Field>
	</FormSection>
</FormPage>
