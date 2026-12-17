<script lang="ts">
	import { page } from '$app/state';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { encryptions, ports } from './encryptions.js';

	/** Server e mittente dell'ente: il collegamento si prova prima di salvare. */
	type Server = Schemas['MailServerView'];
	let open = $state(false);
	let saved = $state<Server | null>(null);
	let form = $state({
		host: '',
		port: 465,
		encryption: 'tls',
		username: '',
		password: '',
		from_address: '',
		from_name: ''
	});
	// la password salvata vale solo per lo stesso server e lo stesso utente
	const keeps = $derived(
		!!saved?.username && saved.username === form.username && saved.host === form.host
	);

	export function edit(server: Server | null | undefined) {
		saved = server ?? null;
		form = {
			host: server?.host ?? '',
			port: server?.port ?? 465,
			encryption: server?.encryption ?? 'tls',
			username: server?.username ?? '',
			password: '',
			from_address: server?.from_address ?? '',
			from_name: server?.from_name ?? page.data.site?.name ?? ''
		};
		open = true;
	}

	const save = () =>
		api('/mail-server', {
			method: 'PUT',
			body: {
				...form,
				username: form.username || null,
				password: form.password || null
			} satisfies Schemas['MailServerInput']
		});
</script>

<FormDialog
	bind:open
	title={m.mail_server_title()}
	description={m.mail_server_dialog_hint()}
	submitLabel={m.pm_paypal_save()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="ms-name">{m.mail_server_from_name()}</Field.FieldLabel>
			<Input id="ms-name" required maxlength={100} bind:value={form.from_name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ms-from">{m.mail_server_from_address()}</Field.FieldLabel>
			<Input
				id="ms-from"
				type="email"
				autocomplete="off"
				required
				placeholder="segreteria@esempio.it"
				bind:value={form.from_address}
			/>
			<Field.FieldDescription>{m.mail_server_from_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ms-host">{m.mail_server_host()}</Field.FieldLabel>
			<Input
				id="ms-host"
				class="font-mono"
				autocomplete="off"
				required
				placeholder="smtp.esempio.it"
				bind:value={form.host}
			/>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="ms-enc">{m.mail_server_encryption()}</Field.FieldLabel>
				<Choice
					id="ms-enc"
					items={Object.entries(encryptions).map(([value, label]) => ({ value, label: label() }))}
					bind:value={form.encryption}
					onchange={(v) => (form.port = ports[v])}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ms-port">{m.mail_server_port()}</Field.FieldLabel>
				<Input id="ms-port" type="number" min="1" max="65535" required bind:value={form.port} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="ms-user">{m.mail_server_username()}</Field.FieldLabel>
			<Input id="ms-user" autocomplete="off" bind:value={form.username} />
			<Field.FieldDescription>{m.mail_server_username_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ms-pass">{m.mail_server_password()}</Field.FieldLabel>
			<Input
				id="ms-pass"
				type="password"
				autocomplete="new-password"
				disabled={!form.username}
				required={!!form.username && !keeps}
				bind:value={form.password}
			/>
			<Field.FieldDescription>
				{keeps ? m.pm_paypal_secret_keep() : m.mail_server_password_hint()}
			</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
