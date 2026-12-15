<script lang="ts">
	import MailIcon from '@lucide/svelte/icons/mail';
	import MailOpenIcon from '@lucide/svelte/icons/mail-open';
	import { api } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/**
	 * Le comunicazioni dell'ente (avvisi, ricevute, conferme), dalla più recente. Aprire la pagina
	 * le segna come viste, come aprire il campanello; le nuove restano evidenziate finché si è qui.
	 */
	let { data }: PageProps = $props();

	$effect(() => {
		if (!data.center.unread) return;
		// segnarle viste è un di più: se non riesce, restano nuove alla prossima visita
		api('/notifications/seen', { method: 'POST' }).catch(() => {});
	});
</script>

<svelte:head><title>{m.portal_nav_messages()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.portal_nav_messages()} description={m.portal_messages_description()} />

{#if data.center.items.length === 0}
	<EmptyState title={m.notifications_none()} />
{:else}
	<ul class="flex flex-col divide-y overflow-hidden rounded-xl bg-card ring-1 ring-foreground/10">
		{#each data.center.items as n (n.id)}
			<li class="flex gap-4 px-5 py-4 md:px-6">
				<span
					class={[
						'flex size-10 shrink-0 items-center justify-center rounded-full',
						n.unread ? 'bg-primary/10 text-primary' : 'bg-muted text-muted-foreground'
					]}
					aria-hidden="true"
				>
					{#if n.unread}<MailIcon class="size-5" />{:else}<MailOpenIcon class="size-5" />{/if}
				</span>
				<span class="flex min-w-0 flex-1 flex-col gap-1">
					<span class="flex flex-wrap items-center gap-2">
						<span class="font-semibold">{n.subject}</span>
						{#if n.unread}<Chip>{m.notifications_new()}</Chip>{/if}
					</span>
					<span class="text-sm text-muted-foreground">{n.excerpt}</span>
					<span class="text-xs text-muted-foreground">{dateTime(n.queued_at)}</span>
				</span>
			</li>
		{/each}
	</ul>
{/if}
