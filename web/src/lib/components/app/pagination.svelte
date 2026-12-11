<script lang="ts">
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { goto } from '$app/navigation';
	import { page as current } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le pagine sotto un elenco paginato (`Page` dell'API): la pagina corrente sta in `?pagina=`. */
	let { total, perPage }: { total: number; perPage: number } = $props();

	const at = $derived(Math.max(1, Number(current.url.searchParams.get('pagina')) || 1));
	const pages = $derived(Math.max(1, Math.ceil(total / perPage)));
	const from = $derived(total === 0 ? 0 : (at - 1) * perPage + 1);
	const to = $derived(Math.min(total, at * perPage));

	function go(n: number) {
		const q = new URLSearchParams(current.url.search); // eslint-disable-line svelte/prefer-svelte-reactivity
		if (n <= 1) q.delete('pagina');
		else q.set('pagina', String(n));
		const s = q.toString();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${current.url.pathname}${s ? `?${s}` : ''}`, { reset: false, replace: true });
	}
</script>

{#if total > 0}
	<nav class="flex items-center justify-between gap-3 text-sm" aria-label={m.table_pages()}>
		<p class="text-muted-foreground" aria-live="polite">{m.table_range({ from, to, total })}</p>
		<div class="flex items-center gap-2">
			<Button
				variant="outline"
				size="icon-sm"
				aria-label={m.table_previous()}
				disabled={at <= 1}
				onclick={() => go(at - 1)}
			>
				<ChevronLeftIcon />
			</Button>
			<span>{m.table_page({ page: at, pages })}</span>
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
