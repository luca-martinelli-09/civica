<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import CodeInput from '#lib/components/auth/code-input.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import PasskeysSection from '#lib/components/auth/passkeys-section.svelte';
	import RecoveryCodesList from '../../recovery-codes-list.svelte';
	import type { PageProps } from './$types';

	/** Il proprio profilo: dati, password, verifica in due passaggi, passkey e sessioni aperte. */
	let { data }: PageProps = $props();
	const p = $derived(data.profile);
	type Session = Schemas['OperatorSessionRow'];

	let error = $state<string | null>(null);
	let confirmation = $state<Confirmation | null>(null);

	let editing = $state(false);
	let form = $state<Schemas['OperatorInput']>({ name: '', email: '' });
	const edit = () => ((form = { name: p.name, email: p.email }), (editing = true));

	let changing = $state(false);
	let password = $state<Schemas['PasswordChange']>({ current_password: '', password: '' });
	let repeat = $state('');
	const mismatch = $derived(repeat.length > 0 && password.password !== repeat);
	function changePassword() {
		password = { current_password: '', password: '' };
		repeat = '';
		changing = true;
	}

	let regenerating = $state(false);
	let code = $state('');
	let codes = $state<string[] | null>(null);
	async function regenerate() {
		const res = await api<Schemas['RecoveryCodes']>('/platform/profile/recovery-codes', {
			method: 'POST',
			body: { code } satisfies Schemas['CodeRequest']
		});
		codes = res.recovery_codes;
	}

	async function revoke(s: Session) {
		error = null;
		try {
			await api(`/platform/profile/sessions/${s.id}`, { method: 'DELETE' });
			toast(m.console_session_closed());
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const revokeOthers = () =>
		(confirmation = {
			title: m.console_sessions_close_others(),
			run: async () => {
				await api('/platform/profile/sessions', { method: 'DELETE' });
				await invalidateAll();
			}
		});
	const others = $derived(p.sessions.filter((s) => !s.current).length);
</script>

<svelte:head><title>{m.console_profile()} · {m.console_title()}</title></svelte:head>

<PageHeader title={m.console_profile()} description={m.console_profile_description()} />
{#if error}<ErrorAlert message={error} />{/if}

<div class="grid gap-6 lg:grid-cols-2">
	<PageSection title={m.console_profile_data()}>
		{#snippet action()}<Button variant="outline" size="sm" onclick={edit}>{m.console_edit()}</Button
			>{/snippet}
		<DescList
			items={[
				{ label: m.console_operator_name(), value: p.name },
				{ label: m.login_email(), value: p.email },
				{
					label: m.console_last_access(),
					value: p.last_login_at ? dateTime(p.last_login_at) : null
				}
			]}
		/>
	</PageSection>
	<PageSection title={m.console_security()}>
		<DescList
			items={[
				{ label: m.login_password(), value: '••••••••••••' },
				{
					label: m.console_2fa(),
					value: p.two_factor ? m.console_2fa_on() : m.console_2fa_off()
				},
				{
					label: m.console_recovery_codes(),
					value: m.console_recovery_codes_left({ count: p.recovery_codes_left })
				}
			]}
		/>
		<div class="flex flex-wrap gap-2">
			<Button variant="outline" size="sm" onclick={changePassword}
				>{m.console_change_password()}</Button
			>
			{#if p.two_factor}
				<Button
					variant="outline"
					size="sm"
					onclick={() => ((code = ''), (codes = null), (regenerating = true))}
					>{m.console_new_recovery_codes()}</Button
				>
			{/if}
		</div>
	</PageSection>
</div>

{#snippet sessionRow(s: Session)}
	<li class="flex flex-wrap items-center justify-between gap-3 py-3 first:pt-0 last:pb-0">
		<div class="min-w-0 text-sm">
			<span class="block font-medium break-words">{s.user_agent ?? m.console_unknown_device()}</span
			>
			<span class="block text-xs text-muted-foreground">
				<span class="font-mono">{s.ip ?? '—'}</span> · {m.console_session_since({
					date: dateTime(s.created_at)
				})}
			</span>
		</div>
		{#if s.current}
			<Chip tone="success">{m.console_session_current()}</Chip>
		{:else}
			<Button variant="outline" size="sm" onclick={() => revoke(s)}
				>{m.console_session_close()}</Button
			>
		{/if}
	</li>
{/snippet}

<PasskeysSection
	passkeys={data.passkeys}
	base="/platform/passkeys"
	description={m.console_passkeys_description()}
/>

<PageSection title={m.console_sessions()} count={p.sessions.length}>
	{#snippet action()}
		{#if others}
			<Button variant="outline" size="sm" onclick={revokeOthers}
				>{m.console_sessions_close_others()}</Button
			>
		{/if}
	{/snippet}
	<ul class="flex flex-col divide-y">
		{#each p.sessions as s (s.id)}{@render sessionRow(s)}{/each}
	</ul>
</PageSection>

<ConfirmDialog bind:confirmation />
<FormDialog
	bind:open={editing}
	title={m.console_profile_data()}
	onsubmit={() => api('/platform/profile', { method: 'PUT', body: form })}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="pf-name">{m.console_operator_name()}</Field.FieldLabel>
			<Input id="pf-name" name="name" required maxlength={200} bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pf-email">{m.login_email()}</Field.FieldLabel>
			<Input id="pf-email" name="email" type="email" required bind:value={form.email} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
<FormDialog
	bind:open={changing}
	title={m.console_change_password()}
	description={m.console_change_password_hint()}
	doneMessage={m.console_password_changed()}
	onsubmit={async () => {
		if (mismatch) throw new UserError(m.new_password_mismatch());
		await api('/platform/profile/password', { method: 'POST', body: password });
	}}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="current_password">{m.console_current_password()}</Field.FieldLabel>
			<Input
				id="current_password"
				name="current_password"
				type="password"
				autocomplete="current-password"
				required
				bind:value={password.current_password}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pf-password">{m.new_password()}</Field.FieldLabel>
			<Input
				id="pf-password"
				name="password"
				type="password"
				autocomplete="new-password"
				minlength={12}
				maxlength={200}
				required
				bind:value={password.password}
			/>
			<Field.FieldDescription>{m.console_password_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field data-invalid={mismatch ? true : undefined}>
			<Field.FieldLabel for="pf-repeat">{m.new_password_repeat()}</Field.FieldLabel>
			<Input
				id="pf-repeat"
				type="password"
				autocomplete="new-password"
				required
				bind:value={repeat}
				aria-invalid={mismatch ? true : undefined}
			/>
			{#if mismatch}<Field.FieldError>{m.new_password_mismatch()}</Field.FieldError>{/if}
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
<!-- i codici nuovi si mostrano una volta sola: la finestra resta aperta finché non li si salva -->
{#if codes}
	<Dialog.Root open onOpenChange={(o) => !o && ((codes = null), invalidateAll())}>
		<Dialog.Content>
			<Dialog.Header>
				<Dialog.Title>{m.twofa_recovery_title()}</Dialog.Title>
				<Dialog.Description>{m.twofa_recovery_description()}</Dialog.Description>
			</Dialog.Header>
			<RecoveryCodesList {codes} />
			<Dialog.Footer>
				<Button onclick={() => ((codes = null), invalidateAll())}>{m.twofa_recovery_done()}</Button>
			</Dialog.Footer>
		</Dialog.Content>
	</Dialog.Root>
{/if}
<FormDialog
	bind:open={regenerating}
	title={m.console_new_recovery_codes()}
	description={m.console_new_recovery_codes_hint()}
	submitLabel={m.console_generate()}
	doneMessage={m.console_codes_generated()}
	onsubmit={regenerate}
>
	<CodeInput id="pf-code" bind:value={code} />
</FormDialog>
