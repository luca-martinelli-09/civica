<script lang="ts">
	import BadgeCheckIcon from '@lucide/svelte/icons/badge-check';
	import CircleAlertIcon from '@lucide/svelte/icons/circle-alert';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
</script>

<AuthCard title={m.card_check_title()} description={m.verify_code({ code: data.code })}>
	{#if data.card}
		<Alert.Root variant={data.card.valid ? 'default' : 'destructive'}>
			{#if data.card.valid}<BadgeCheckIcon />{:else}<CircleAlertIcon />{/if}
			<Alert.Title>{data.card.valid ? m.card_valid() : m.card_not_valid()}</Alert.Title>
			<Alert.Description>
				<p>{data.card.holder} · {m.card_number({ number: data.card.member_number })}</p>
				<p>{data.card.entity_name}</p>
				{#if data.card.status_label}<p>{data.card.status_label}</p>{/if}
				{#if data.card.covered_until}
					<p>{m.card_until({ date: date(data.card.covered_until) })}</p>
				{/if}
			</Alert.Description>
		</Alert.Root>
	{:else}
		<Alert.Root variant="destructive">
			<CircleAlertIcon />
			<Alert.Title>{m.card_unknown()}</Alert.Title>
		</Alert.Root>
	{/if}
</AuthCard>
