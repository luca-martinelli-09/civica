<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import BotIcon from '@lucide/svelte/icons/bot';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let { apps }: { apps: Schemas['ConnectedApp'][] } = $props();

	let pending = $state(false);
	let error = $state<string | null>(null);

	async function revoke(id: string) {
		pending = true;
		error = null;
		try {
			await api(`/oauth/grants/${id}`, { method: 'DELETE' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}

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
		<Card.Title><h2>{m.connected_apps_title()}</h2></Card.Title>
		<Card.Description>{m.connected_apps_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		{#if error}<ErrorAlert message={error} />{/if}
		{#if apps.length === 0}
			<p class="text-sm text-muted-foreground">{m.connected_apps_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each apps as app (app.id)}
					<li class="flex items-center gap-3 px-3 py-2">
						<BotIcon class="text-muted-foreground" />
						<div class="flex min-w-0 flex-1 flex-col">
							<span class="truncate font-medium">{app.client_name}</span>
							<span class="text-xs text-muted-foreground">
								{app.scope === 'write'
									? m.connected_apps_scope_write()
									: m.connected_apps_scope_read()}
								· {m.connected_apps_created({ date: date(app.created_at) })}
								{#if app.last_used_at}· {m.passkeys_used({ date: date(app.last_used_at) })}{/if}
							</span>
						</div>
						<Button
							variant="outline"
							size="sm"
							aria-label={m.connected_apps_revoke_label({ name: app.client_name })}
							disabled={pending}
							onclick={() =>
								(ask = {
									title: m.connected_apps_revoke_label({ name: app.client_name }),
									run: () => revoke(app.id)
								})}
						>
							{m.connected_apps_revoke()}
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>

<ConfirmDialog bind:confirmation={ask} />
