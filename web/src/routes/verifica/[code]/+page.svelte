<script lang="ts">
	import BadgeCheckIcon from '@lucide/svelte/icons/badge-check';
	import CircleAlertIcon from '@lucide/svelte/icons/circle-alert';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<AuthCard title={m.verify_title()} description={m.verify_code({ code: data.code })}>
	{#if data.found}
		<Alert.Root>
			<BadgeCheckIcon />
			<Alert.Title>{m.verify_valid()}</Alert.Title>
			<Alert.Description>
				<p>{data.found.title} · {new Date(data.found.issued_on).toLocaleDateString(getLocale())}</p>
				<p>{m.verify_issuer({ name: data.found.issuer })}</p>
				{#if data.found.total_cents != null}
					<p>{m.verify_total({ amount: money(data.found.total_cents) })}</p>
				{/if}
			</Alert.Description>
		</Alert.Root>
	{:else}
		<Alert.Root variant="destructive">
			<CircleAlertIcon />
			<Alert.Title>{m.verify_missing()}</Alert.Title>
			<Alert.Description>{m.verify_missing_hint()}</Alert.Description>
		</Alert.Root>
	{/if}
</AuthCard>
