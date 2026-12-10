<script lang="ts">
	import BellIcon from '@lucide/svelte/icons/bell';
	import { api, type Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Centro notifiche: le comunicazioni ricevute da chi accede, le nuove contate sul campanello.
	 * Aprirlo le segna come viste.
	 */
	let { class: className = '' }: { class?: string } = $props();

	let center = $state<Schemas['NotificationCenter'] | null>(null);
	let open = $state(false);
	const load = () =>
		api<Schemas['NotificationCenter']>('/notifications')
			.then((c) => (center = c))
			.catch(() => {});
	$effect(() => {
		load();
	});
	$effect(() => {
		if (!open || !center?.unread) return;
		api('/notifications/seen', { method: 'POST' })
			.then(() => center && (center = { ...center, unread: 0 }))
			.catch(() => {});
	});
	const when = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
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
					<Badge class="absolute -top-1 -right-1 h-4 min-w-4 px-1 text-[10px] tabular-nums">
						{center.unread}
					</Badge>
				{/if}
			</Button>
		{/snippet}
	</Popover.Trigger>
	<Popover.Content class="w-80 p-0" align="end">
		<p class="border-b px-3 py-2 text-sm font-semibold">{m.notifications_title()}</p>
		{#if !center?.items.length}
			<p class="px-3 py-4 text-sm text-muted-foreground">{m.notifications_none()}</p>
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
						<span class="text-xs text-muted-foreground">{when(n.queued_at)}</span>
					</li>
				{/each}
			</ul>
		{/if}
	</Popover.Content>
</Popover.Root>
