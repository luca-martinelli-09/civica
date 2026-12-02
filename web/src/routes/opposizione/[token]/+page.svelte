<script lang="ts">
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import { api } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let done = $state(false);
	const until = $derived(
		data.info
			? new Date(data.info.wait_until).toLocaleString(getLocale(), {
					dateStyle: 'long',
					timeStyle: 'short'
				})
			: ''
	);
	async function object() {
		await api(`/public/access-recovery/${encodeURIComponent(data.token)}/object`, {
			method: 'POST'
		});
		done = true;
	}
</script>

<AuthCard title={m.objection_title()} description={m.objection_description()}>
	{#if !data.info}
		<Alert.Root variant="destructive">
			<Alert.Title>{m.objection_invalid()}</Alert.Title>
		</Alert.Root>
	{:else if done || data.info.objected}
		<Alert.Root>
			<CircleCheckIcon />
			<Alert.Title>{m.objection_done()}</Alert.Title>
			<Alert.Description>{m.objection_done_hint()}</Alert.Description>
		</Alert.Root>
	{:else if data.info.completed}
		<Alert.Root variant="destructive">
			<Alert.Title>{m.objection_too_late()}</Alert.Title>
		</Alert.Root>
	{:else}
		<p class="text-sm">
			{m.objection_text({
				representative: data.info.representative_name,
				email: data.info.new_admin_email,
				until
			})}
		</p>
		<Button variant="destructive" onclick={object}>{m.objection_button()}</Button>
	{/if}
</AuthCard>
