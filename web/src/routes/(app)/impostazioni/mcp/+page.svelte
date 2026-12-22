<script lang="ts">
	import CopyIcon from '@lucide/svelte/icons/copy';
	import { page } from '$app/state';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import * as InputGroup from '#lib/components/ui/input-group/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import ConnectedAppsCard from '../../sicurezza/connected-apps-card.svelte';
	import type { PageProps } from './$types';

	/** Il server MCP dell'ente: l'indirizzo, come collegarlo e gli assistenti collegati da tutti. */
	let { data }: PageProps = $props();

	// lo stesso indirizzo dei metadati OAuth (`oauth::resource_metadata`)
	const address = $derived(`${page.url.origin}/api/mcp`);
	const command = $derived(`claude mcp add --transport http civica ${address}`);

	const guides = [
		{
			title: m.mcp_how_claude,
			steps: [m.mcp_how_claude_1, m.mcp_how_claude_2, m.mcp_how_claude_3]
		},
		{
			title: m.mcp_how_chatgpt,
			steps: [m.mcp_how_chatgpt_1, m.mcp_how_chatgpt_2, m.mcp_how_chatgpt_3]
		},
		{ title: () => 'Claude Code', steps: [m.mcp_how_code_1, m.mcp_how_code_2], command: true },
		{ title: m.mcp_how_other, steps: [m.mcp_how_other_1, m.mcp_how_other_2] }
	];

	async function copy(text: string) {
		await navigator.clipboard.writeText(text);
		toast(m.bookable_link_copied());
	}
</script>

{#snippet copyable(label: string, value: string)}
	<InputGroup.Root>
		<InputGroup.Input readonly {value} aria-label={label} class="font-mono text-sm" />
		<InputGroup.Addon align="inline-end">
			<InputGroup.Button
				size="icon-sm"
				aria-label={m.pay_copy({ what: label })}
				onclick={() => copy(value)}
			>
				<CopyIcon />
			</InputGroup.Button>
		</InputGroup.Addon>
	</InputGroup.Root>
{/snippet}

<svelte:head><title>{m.nav_mcp()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.nav_mcp()} description={m.mcp_description()} />

<PageSection title={m.mcp_address()}>
	{#snippet description()}{m.mcp_address_hint()}{/snippet}
	<div class="max-w-xl">{@render copyable(m.mcp_address(), address)}</div>
	<ul class="flex list-disc flex-col gap-1 pl-5 text-sm">
		<li>{m.mcp_access_account()}</li>
		<li>{m.mcp_access_limits()}</li>
		<li>{m.mcp_access_log()}</li>
	</ul>
</PageSection>

<PageSection title={m.mcp_how_title()}>
	{#snippet description()}{m.mcp_how_description()}{/snippet}
	<div class="grid gap-x-8 gap-y-6 lg:grid-cols-2">
		{#each guides as guide (guide.title)}
			<div class="flex min-w-0 flex-col gap-2 text-sm">
				<h3 class="font-medium">{guide.title()}</h3>
				<ol class="flex list-decimal flex-col gap-1 pl-5">
					{#each guide.steps as step, i (step)}
						<li>
							{step()}
							{#if guide.command && i === 0}
								<div class="mt-1">{@render copyable(guide.title(), command)}</div>
							{/if}
						</li>
					{/each}
				</ol>
			</div>
		{/each}
	</div>
</PageSection>

<ConnectedAppsCard apps={data.connections} everyone />
