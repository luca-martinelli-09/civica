<script lang="ts">
	import { api, errorText, type Schemas } from '#lib/api.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';

	/**
	 * I canali delle notifiche di una persona: email e Telegram, con l'id Telegram. `path` è la
	 * risorsa: quella della scheda in segreteria o `/portal/notification-channels` per sé.
	 */
	let { path, channels }: { path: string; channels: Schemas['NotificationChannels'] } = $props();

	// una copia da modificare: si salva col pulsante
	// svelte-ignore state_referenced_locally
	let form = $state({
		email: channels.email,
		telegram: channels.telegram,
		telegram_id: channels.telegram_id ?? ''
	});
	let error = $state<string | null>(null);
	let saving = $state(false);

	const personal = $derived(path === '/portal/notification-channels');
	// svelte-ignore state_referenced_locally
	let verified = $state(channels.telegram ? channels.telegram_id : null);
	let sentTo = $state('');
	let code = $state('');
	const chat = $derived(form.telegram_id.trim());
	const verify = $derived(form.telegram && chat !== verified);

	async function challenge() {
		saving = true;
		error = null;
		code = '';
		const target = chat;
		try {
			await api(`${path}/verification`, { method: 'POST', body: { telegram_id: target } });
			sentTo = target;
		} catch (e) {
			error = errorText(e);
		} finally {
			saving = false;
		}
	}

	const botHint = $derived(
		channels.telegram_bot
			? m.nc_telegram_own_bot({ bot: `@${channels.telegram_bot}` })
			: channels.telegram_available
				? m.nc_telegram_platform_bot()
				: m.nc_telegram_no_bot()
	);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		saving = true;
		try {
			await api(path, {
				method: 'PUT',
				body: {
					email: form.email,
					telegram: form.telegram,
					telegram_id: form.telegram ? chat : null,
					verification_code: verify ? code : null
				} satisfies Schemas['NotificationChannelsInput']
			});
			verified = form.telegram ? chat : null;
			sentTo = code = '';
			toast(m.nc_saved());
		} catch (e) {
			error = errorText(e);
		} finally {
			saving = false;
		}
	}
</script>

<PageSection title={m.nc_title()}>
	{#snippet description()}{m.nc_hint()}{/snippet}
	<form class="flex flex-col gap-4" onsubmit={save}>
		<label class="flex min-h-11 items-center gap-3 text-sm">
			<Switch bind:checked={form.email} />
			<span>
				<span class="block font-medium">{m.nc_email()}</span>
				<span class="text-muted-foreground">{m.nc_email_hint()}</span>
			</span>
		</label>
		<label class="flex min-h-11 items-center gap-3 text-sm">
			<Switch
				bind:checked={form.telegram}
				disabled={saving || !channels.telegram_available || (!personal && !verified)}
			/>
			<span>
				<span class="block font-medium">{m.nc_telegram()}</span>
				<span class="text-muted-foreground">{botHint}</span>
			</span>
		</label>
		{#if personal && form.telegram}
			<Field.Field>
				<Field.FieldLabel for="nc-telegram-id">{m.nc_telegram_id()}</Field.FieldLabel>
				<Input
					id="nc-telegram-id"
					disabled={saving}
					inputmode="numeric"
					autocomplete="off"
					placeholder="123456789"
					required={form.telegram}
					bind:value={form.telegram_id}
				/>
				<Field.FieldDescription>{m.nc_telegram_id_hint()}</Field.FieldDescription>
			</Field.Field>
			{#if verify}
				<Button type="button" variant="outline" disabled={!chat || saving} onclick={challenge}
					>{m.nc_telegram_send()}</Button
				>
				{#if sentTo && sentTo === chat}
					<Field.Field>
						<Field.FieldLabel for="nc-code">{m.nc_telegram_code()}</Field.FieldLabel>
						<Input
							id="nc-code"
							inputmode="numeric"
							autocomplete="one-time-code"
							pattern={'[0-9]{8}'}
							required
							bind:value={code}
						/>
					</Field.Field>
				{/if}
			{/if}
		{:else if !personal}
			<p class="text-sm text-muted-foreground">{m.nc_telegram_portal()}</p>
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}
		<div>
			<Button
				type="submit"
				variant="outline"
				size="sm"
				disabled={saving || (verify && (chat !== sentTo || code.length !== 8))}>{m.save()}</Button
			>
		</div>
	</form>
</PageSection>
