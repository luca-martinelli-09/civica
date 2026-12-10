<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import KeyRoundIcon from '@lucide/svelte/icons/key-round';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { createPasskey, isCancelled, passkeysSupported } from '#lib/passkey.js';

	let { passkeys }: { passkeys: Schemas['PasskeyInfo'][] } = $props();

	let name = $state('');
	let pending = $state(false);
	let error = $state<string | null>(null);
	const supported = passkeysSupported();

	async function run(action: () => Promise<void>) {
		pending = true;
		error = null;
		try {
			await action();
			await invalidateAll();
		} catch (e) {
			if (!isCancelled(e)) error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}

	function add(event: SubmitEvent) {
		event.preventDefault();
		run(async () => {
			await createPasskey(name);
			name = '';
		});
	}

	const remove = (id: string) => run(() => api(`/auth/passkeys/${id}`, { method: 'DELETE' }));

	const date = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), {
			day: 'numeric',
			month: 'short',
			year: 'numeric'
		});
	let ask = $state<Confirmation | null>(null);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.passkeys_title()}</h2></Card.Title>
		<Card.Description>{m.passkeys_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		{#if error}<ErrorAlert message={error} />{/if}

		{#if passkeys.length > 0}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each passkeys as passkey (passkey.id)}
					<li class="flex items-center gap-3 px-3 py-2">
						<KeyRoundIcon class="text-muted-foreground" />
						<div class="flex min-w-0 flex-1 flex-col">
							<span class="truncate font-medium">{passkey.name}</span>
							<span class="text-xs text-muted-foreground">
								{m.passkeys_created({ date: date(passkey.created_at) })}
								{#if passkey.last_used_at}· {m.passkeys_used({
										date: date(passkey.last_used_at)
									})}{/if}
							</span>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.passkeys_remove({ name: passkey.name })}
							disabled={pending}
							onclick={() =>
								(ask = {
									title: m.passkeys_remove({ name: passkey.name }),
									run: () => remove(passkey.id)
								})}
						>
							<Trash2Icon />
						</Button>
					</li>
				{/each}
			</ul>
		{/if}

		{#if supported}
			<form id="passkey" onsubmit={add}>
				<Field.Field>
					<Field.FieldLabel for="passkey-name">{m.passkeys_name_label()}</Field.FieldLabel>
					<Input
						id="passkey-name"
						maxlength={60}
						placeholder={m.passkeys_name_placeholder()}
						bind:value={name}
					/>
				</Field.Field>
			</form>
			<Button type="submit" form="passkey" class="self-start" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.passkeys_add()}
			</Button>
		{:else}
			<p class="text-sm text-muted-foreground">{m.passkeys_unsupported()}</p>
		{/if}
	</Card.Content>
</Card.Root>

<ConfirmDialog bind:confirmation={ask} />
