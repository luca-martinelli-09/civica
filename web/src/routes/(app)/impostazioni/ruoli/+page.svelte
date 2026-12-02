<script lang="ts">
	import { resolve } from '$app/paths';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reachLabel } from '#lib/permissions.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>{m.nav_roles()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.nav_roles()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.roles_description()}</p>
	</div>
	<Button href={resolve('/(app)/impostazioni/ruoli/[id]', { id: 'nuovo' })}>
		<PlusIcon data-icon="inline-start" />
		{m.roles_new()}
	</Button>
</header>

<Card.Root class="max-w-3xl">
	<Card.Content>
		<ul class="flex flex-col divide-y">
			{#each data.roles.roles as role (role.id)}
				<li>
					<a
						class="flex items-center gap-3 py-3 hover:text-primary"
						href={resolve('/(app)/impostazioni/ruoli/[id]', { id: role.id })}
					>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{role.name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<Badge variant={role.reach === 'all' ? 'secondary' : 'outline'}>
									{reachLabel[role.reach]?.() ?? role.reach}
								</Badge>
								<span>
									{role.is_system
										? m.roles_all_permissions()
										: role.permissions.length > 0
											? m.role_permissions_count({ count: role.permissions.length })
											: m.roles_no_permissions()}
								</span>
							</div>
						</div>
						<span class="text-sm whitespace-nowrap text-muted-foreground">
							{m.roles_holders({ count: role.holders })}
						</span>
						<ChevronRightIcon class="text-muted-foreground" />
					</a>
				</li>
			{/each}
		</ul>
	</Card.Content>
</Card.Root>
