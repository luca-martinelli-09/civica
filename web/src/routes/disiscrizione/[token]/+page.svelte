<script lang="ts">
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import { api } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let done = $state(false);
	const names: Record<string, () => string> = { digest: m.pref_digest };
	async function confirm() {
		await api(`/public/unsubscribe/${encodeURIComponent(data.token)}`, { method: 'POST' });
		done = true;
	}
</script>

<AuthCard title={m.unsub_title()} description={m.unsub_description()}>
	{#if !data.info}
		<Alert.Root variant="destructive">
			<Alert.Title>{m.unsub_invalid()}</Alert.Title>
		</Alert.Root>
	{:else if done}
		<Alert.Root>
			<CircleCheckIcon />
			<Alert.Title
				>{m.unsub_done({ what: names[data.info.category]?.() ?? data.info.category })}</Alert.Title
			>
			<Alert.Description>{m.unsub_service()}</Alert.Description>
		</Alert.Root>
	{:else}
		<p class="text-sm">
			{m.unsub_confirm({ what: names[data.info.category]?.() ?? data.info.category })}
		</p>
		<Button onclick={confirm}>{m.unsub_button()}</Button>
	{/if}
</AuthCard>
