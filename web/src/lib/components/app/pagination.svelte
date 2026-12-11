<script lang="ts">
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { goto } from '$app/navigation';
	import { page as current } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Select from '#lib/components/ui/select/index.js';
	import { PAGE_SIZES } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Le pagine sotto un elenco paginato (`Page` dell'API): la pagina sta in `?pagina=`, le righe
	 * per pagina in `?righe=` (25, 50, 100; il load le passa all'API con `pageParams`).
	 */
	let { total, perPage }: { total: number; perPage: number } = $props();

	const at = $derived(Math.max(1, Number(current.url.searchParams.get('pagina')) || 1));
	const pages = $derived(Math.max(1, Math.ceil(total / perPage)));
	const from = $derived(total === 0 ? 0 : (at - 1) * perPage + 1);
	const to = $derived(Math.min(total, at * perPage));

	function go(n: number, size = perPage) {
		const q = new URLSearchParams(current.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		if (n <= 1) q.delete('pagina');
		else q.set('pagina', String(n));
		if (size === PAGE_SIZES[0]) q.delete('righe');
		else q.set('righe', String(size));
		const s = q.toString();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${current.url.pathname}${s ? `?${s}` : ''}`, { reset: false, replace: true });
	}
</script>

<!-- anche senza righe se la pagina è oltre la fine: lo stato vuoto lì tace -->
{#if total > 0 || at > 1}
	<nav class="flex items-center justify-between gap-3 text-sm" aria-label={m.table_pages()}>
		{#if at > pages}
			<!-- un indirizzo vecchio o filtri cambiati: niente «2451–131 di 131» -->
			<p class="text-muted-foreground" aria-live="polite">
				{m.table_past_end({ page: at, total })}
				<Button variant="link" size="sm" class="h-auto p-0" onclick={() => go(pages)}>
					{m.table_last_page()}
				</Button>
			</p>
		{:else}
			<p class="whitespace-nowrap text-muted-foreground" aria-live="polite">
				{m.table_range({ from, to, total })}
			</p>
		{/if}
		<div class="flex items-center gap-2">
			<Select.Root type="single" value={String(perPage)} onValueChange={(v) => go(1, Number(v))}>
				<Select.Trigger size="sm" class="w-auto" aria-label={m.table_per_page()}>
					{m.table_per_page_value({ count: perPage })}
				</Select.Trigger>
				<Select.Content>
					{#each PAGE_SIZES as n (n)}
						<Select.Item value={String(n)}>{m.table_per_page_value({ count: n })}</Select.Item>
					{/each}
				</Select.Content>
			</Select.Root>
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.table_previous()}
				disabled={at <= 1}
				onclick={() => go(at - 1)}
			>
				<ChevronLeftIcon />
			</Button>
			<span class="hidden whitespace-nowrap sm:inline">{m.table_page({ page: at, pages })}</span>
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.table_next()}
				disabled={at >= pages}
				onclick={() => go(at + 1)}
			>
				<ChevronRightIcon />
			</Button>
		</div>
	</nav>
{/if}
