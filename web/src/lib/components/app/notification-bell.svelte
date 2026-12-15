<script lang="ts">
	import BellIcon from '@lucide/svelte/icons/bell';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { dateTime } from '#lib/format.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Centro notifiche: le comunicazioni ricevute da chi accede, le nuove contate sul campanello.
	 * Aprirlo le segna come viste.
	 */
	let { class: className = '' }: { class?: string } = $props();

	let center = $state<Schemas['NotificationCenter'] | null>(null);
	let open = $state(false);
	let error = $state<string | null>(null);
	const load = () =>
		api<Schemas['NotificationCenter']>('/notifications')
			.then((c) => ((center = c), (error = null)))
			.catch((e) => (error = e instanceof ApiError ? e.message : m.error_internal()));
	$effect(() => {
		load();
	});
	$effect(() => {
		if (!open || !center?.unread) return;
		api('/notifications/seen', { method: 'POST' })
			.then(() => center && (center = { ...center, unread: 0 }))
			// segnarle viste è un di più: se non riesce, restano nuove alla prossima apertura
			.catch(() => {});
	});
</script>

<Popover.Root bind:open>
	<Popover.Trigger>
		{#snippet child({ props })}
			<Button
				{...props}
				variant="ghost"
				size="icon"
				class="relative {className}"
				aria-label={center?.unread
					? m.notifications_unread({ count: center.unread })
					: m.notifications_title()}
			>
				<BellIcon />
				{#if center?.unread}
					<Badge
						class="absolute top-0 right-0 h-4 min-w-4 px-1 text-[10px] tabular-nums pointer-coarse:top-1 pointer-coarse:right-1"
					>
						{center.unread}
					</Badge>
				{/if}
			</Button>
		{/snippet}
	</Popover.Trigger>
	<Popover.Content class="w-80 p-0" align="end">
		<p class="border-b px-3 py-2 text-sm font-semibold">{m.notifications_title()}</p>
		{#if error}
			<div class="p-3"><ErrorAlert message={error} /></div>
		{:else if !center?.items.length}
			<div class="px-3 py-2"><EmptyState compact title={m.notifications_none()} /></div>
		{:else}
			<ul class="flex max-h-96 flex-col divide-y overflow-y-auto">
				{#each center.items as n (n.id)}
					<li class="flex flex-col gap-0.5 px-3 py-2 text-sm">
						<span class="flex items-start gap-2">
							{#if n.unread}<span
									class="mt-1.5 size-2 shrink-0 rounded-full bg-primary"
									role="img"
									aria-label={m.notifications_new()}
								></span>{/if}
							<span class="font-medium">{n.subject}</span>
						</span>
						<span class="line-clamp-2 text-muted-foreground">{n.excerpt}</span>
						<span class="text-xs text-muted-foreground">{dateTime(n.queued_at)}</span>
					</li>
				{/each}
			</ul>
		{/if}
	</Popover.Content>
</Popover.Root>
