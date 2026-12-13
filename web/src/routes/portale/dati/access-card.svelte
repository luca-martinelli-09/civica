<script lang="ts">
	import KeyRoundIcon from '@lucide/svelte/icons/key-round';
	import MailIcon from '@lucide/svelte/icons/mail';
	import { resolve } from '$app/paths';
	import { api, UserError, type Me, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { chooseLanguage, languageNames } from '#lib/language.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale, locales } from '#lib/paraglide/runtime.js';

	/**
	 * L'accesso di chi entra: l'email di accesso, che segue quella principale solo dopo il link di
	 * conferma mandato lì, la password (cambiata con quella attuale) e la lingua.
	 */
	let { me, profile: p }: { me: Me; profile: Schemas['PortalProfile'] } = $props();

	const same = (a?: string | null, b?: string | null) =>
		!!a && !!b && a.toLowerCase() === b.toLowerCase();
	// l'email principale è un'altra e non è già quella in attesa di conferma
	const suggested = $derived(
		p.email && !same(p.email, me.email) && !same(p.email, me.pending_email) ? p.email : null
	);

	let emailOpen = $state(false);
	let email = $state('');
	function changeEmail(value = '') {
		email = value;
		emailOpen = true;
	}
	const requestEmail = () =>
		api('/me/email-change', {
			method: 'POST',
			body: { email } satisfies Schemas['EmailChangeRequest']
		});

	let passwordOpen = $state(false);
	let pw = $state({ current_password: '', password: '', repeat: '' });
	function changePassword() {
		pw = { current_password: '', password: '', repeat: '' };
		passwordOpen = true;
	}
	async function savePassword() {
		if (pw.password !== pw.repeat) throw new UserError(m.new_password_mismatch());
		await api('/me/password', {
			method: 'PUT',
			body: {
				current_password: pw.current_password,
				password: pw.password
			} satisfies Schemas['AccountPasswordChange']
		});
	}

	let locale = $state(getLocale());
</script>

<PageSection title={m.portal_data_access()}>
	<DescList items={[{ label: m.portal_data_access_email(), value: me.email }]} />
	{#if me.pending_email}
		<p class="rounded-lg bg-muted px-4 py-3 text-sm" role="status">
			{m.portal_data_login_email_pending({ email: me.pending_email })}
		</p>
	{/if}
	{#if suggested}
		<div class="flex flex-col gap-2 rounded-lg border px-4 py-3">
			<p class="text-sm">{m.portal_data_login_email_suggest({ email: suggested })}</p>
			<Button class="self-start" onclick={() => changeEmail(suggested)}>
				<MailIcon data-icon="inline-start" />
				{m.portal_data_login_email_use()}
			</Button>
		</div>
	{/if}
	<Button variant="outline" class="self-start" onclick={() => changeEmail()}>
		<MailIcon data-icon="inline-start" />
		{m.portal_data_login_email_change()}
	</Button>

	<Field.Field>
		<Field.FieldLabel for="dati-lingua">{m.language()}</Field.FieldLabel>
		<Choice
			id="dati-lingua"
			items={locales.map((l) => ({ value: l, label: languageNames[l] }))}
			bind:value={locale}
			onchange={(l) => chooseLanguage(l)}
		/>
	</Field.Field>

	{#if me.has_password}
		<Button variant="outline" class="self-start" onclick={changePassword}>
			<KeyRoundIcon data-icon="inline-start" />
			{m.portal_data_password_change()}
		</Button>
	{:else}
		<div class="flex flex-col gap-1">
			<Button variant="outline" class="self-start" href={resolve('/password-dimenticata')}>
				<KeyRoundIcon data-icon="inline-start" />
				{m.portal_data_password()}
			</Button>
			<p class="text-sm text-muted-foreground">{m.portal_data_password_hint()}</p>
		</div>
	{/if}
</PageSection>

<FormDialog
	bind:open={emailOpen}
	title={m.portal_data_login_email_use()}
	description={m.portal_data_login_email_hint()}
	submitLabel={m.portal_data_login_email_send()}
	doneMessage={m.portal_data_login_email_sent()}
	onsubmit={requestEmail}
>
	<Field.Field>
		<Field.FieldLabel for="dati-login-email">{m.portal_data_login_email_new()}</Field.FieldLabel>
		<Input
			id="dati-login-email"
			name="email"
			type="email"
			autocomplete="email"
			required
			bind:value={email}
		/>
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={passwordOpen}
	title={m.portal_data_password_change()}
	description={m.portal_data_password_change_hint()}
	doneMessage={m.portal_data_password_changed()}
	onsubmit={savePassword}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="dati-current-password"
				>{m.portal_data_password_current()}</Field.FieldLabel
			>
			<Input
				id="dati-current-password"
				name="current_password"
				type="password"
				autocomplete="current-password"
				required
				bind:value={pw.current_password}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="dati-new-password">{m.new_password()}</Field.FieldLabel>
			<Input
				id="dati-new-password"
				name="password"
				type="password"
				autocomplete="new-password"
				minlength={10}
				maxlength={200}
				required
				bind:value={pw.password}
			/>
			<Field.FieldDescription>{m.new_password_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="dati-repeat-password">{m.new_password_repeat()}</Field.FieldLabel>
			<Input
				id="dati-repeat-password"
				type="password"
				autocomplete="new-password"
				required
				bind:value={pw.repeat}
			/>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
